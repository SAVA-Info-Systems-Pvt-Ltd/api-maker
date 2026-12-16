//! The requests of the encrypted channel a process saw lately : none is taken twice ([`crate::secure`]).
//!
//! - **A session which counts its requests** (the admin panel does : `c` in the head of a request, from 1 on) is
//!   remembered by its name, with the highest count it sent and a window of the [`WINDOW`] counts below it, a bit
//!   each, as IPsec and DTLS do it : a count is taken once, in whatever order the requests arrive, and one which is
//!   further behind than the window is refused. That is 150 bytes a session, however many requests it sends.
//! - **A request which is not counted** (a panel of before the counts, still open in a browser) says 16 random
//!   bytes, which are remembered until a request sent then is too old to be taken.
//!
//! What is remembered is forgotten once nothing it could refuse would be taken anyway : a request is taken within
//! five minutes of the clock of the server only, so what was not heard of for [`FORGET_AFTER_MS`] is not needed any
//! more. And it has a size : [`MOST_SESSIONS`] sessions and [`MOST_NONCES`] nonces. A handshake asks for no proof of
//! who starts a session, so whoever wants to can start as many as it likes : when the room is full, a session
//! which is not known yet is told the server is busy, and the ones which are known go on. Everything is kept in
//! [`SHARDS`] parts with a lock each, found by the first byte of the name : two requests wait for each other only
//! when they fall into the same part, for as long as a look into a map takes.

use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::sync::atomic::{AtomicUsize, Ordering};

use parking_lot::Mutex;

/// Bytes of the name of a session, and of the nonce of a request which is not counted.
pub(crate) const NAME_LEN: usize = 16;
/// The counts below the highest one of a session which are still told apart.
pub(crate) const WINDOW: u64 = 1024;
const WORDS: usize = (WINDOW / 64) as usize;
/// The parts everything is kept in.
const SHARDS: usize = 64;
/// The most sessions which are remembered at the same time, and the most nonces.
pub(crate) const MOST_SESSIONS: usize = 100_000;
pub(crate) const MOST_NONCES: usize = 200_000;
/// A part is looked through for what can be forgotten this often.
const SWEEP_EVERY_MS: i64 = 60_000;

/// What a request is, among the ones seen lately.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Seen {
    /// It comes for the first time : it is remembered from now on.
    First,
    /// It came already, or is further behind the others of its session than the window : it is not taken.
    Again,
    /// There is no room to remember one more session, or one more nonce.
    Full,
}

/// The requests a session sent : the highest count, and which of the [`WINDOW`] counts below it came.
#[derive(Debug, Clone)]
struct Counts {
    highest: u64,
    /// Bit `i` : the count `highest - i` came.
    came: [u64; WORDS],
    /// When the session was last heard of.
    heard_at: i64,
}

impl Counts {
    /// Takes a count : whether it comes for the first time. The counts begin at 1 : 0 is none.
    fn take(&mut self, count: u64) -> bool {
        if count == 0 {
            return false;
        }
        if count > self.highest {
            self.shift(count - self.highest);
            self.highest = count;
            self.came[0] |= 1;
            return true;
        }
        let behind = self.highest - count;
        if behind >= WINDOW {
            return false;
        }
        let (word, bit) = ((behind / 64) as usize, 1_u64 << (behind % 64));
        if self.came[word] & bit != 0 {
            return false;
        }
        self.came[word] |= bit;
        true
    }

    /// Moves every count `by` places further behind the highest one : what leaves the window is forgotten.
    fn shift(&mut self, by: u64) {
        if by >= WINDOW {
            self.came = [0; WORDS];
            return;
        }
        let (words, bits) = ((by / 64) as usize, (by % 64) as u32);
        for at in (0..WORDS).rev() {
            let from = at.checked_sub(words);
            let low = from.map_or(0, |from| self.came[from]);
            let lower = from.and_then(|from| from.checked_sub(1)).map_or(0, |from| self.came[from]);
            self.came[at] = if bits == 0 { low } else { (low << bits) | (lower >> (64 - bits)) };
        }
    }
}

/// A part of what is remembered.
#[derive(Debug, Default)]
struct Shard {
    sessions: HashMap<[u8; NAME_LEN], Counts>,
    /// The nonces, each with when it may be forgotten.
    nonces: HashMap<[u8; NAME_LEN], i64>,
    swept_at: i64,
}

/// The requests of the encrypted channel seen lately.
#[derive(Debug)]
pub(crate) struct Replays {
    shards: Vec<Mutex<Shard>>,
    sessions: AtomicUsize,
    nonces: AtomicUsize,
    /// How long a session, and a nonce, is remembered after it was last heard of, in milliseconds.
    forget_after: i64,
    most_sessions: usize,
    most_nonces: usize,
}

impl Replays {
    /// Nothing seen yet. `forget_after` : how long after it was last heard of a session, or a nonce, is forgotten,
    /// in milliseconds : longer than a request is taken after it was sent.
    pub(crate) fn new(forget_after: i64) -> Self {
        Self::with(forget_after, MOST_SESSIONS, MOST_NONCES)
    }

    fn with(forget_after: i64, most_sessions: usize, most_nonces: usize) -> Self {
        Self {
            shards: (0..SHARDS).map(|_| Mutex::new(Shard::default())).collect(),
            sessions: AtomicUsize::new(0),
            nonces: AtomicUsize::new(0),
            forget_after,
            most_sessions,
            most_nonces,
        }
    }

    /// The part a name is kept in, with what is too old swept out of it now and then.
    fn shard(&self, name: &[u8; NAME_LEN], now: i64) -> parking_lot::MutexGuard<'_, Shard> {
        let mut shard = self.shards[usize::from(name[0]) % SHARDS].lock();
        if now - shard.swept_at > SWEEP_EVERY_MS {
            let before = (shard.sessions.len(), shard.nonces.len());
            let forget_after = self.forget_after;
            shard.sessions.retain(|_, counts| counts.heard_at + forget_after > now);
            shard.nonces.retain(|_, until| *until > now);
            shard.swept_at = now;
            self.sessions.fetch_sub(before.0 - shard.sessions.len(), Ordering::Relaxed);
            self.nonces.fetch_sub(before.1 - shard.nonces.len(), Ordering::Relaxed);
        }
        shard
    }

    /// Takes the request a session counts as its `count`th, at `now` (milliseconds).
    pub(crate) fn counted(&self, session: [u8; NAME_LEN], count: u64, now: i64) -> Seen {
        let mut shard = self.shard(&session, now);
        match shard.sessions.entry(session) {
            Entry::Occupied(mut known) => {
                let counts = known.get_mut();
                counts.heard_at = now;
                if counts.take(count) { Seen::First } else { Seen::Again }
            }
            Entry::Vacant(new) => {
                // One more than there is room for : the count of all of them says so, not the one of this part.
                if self.sessions.fetch_add(1, Ordering::Relaxed) >= self.most_sessions {
                    self.sessions.fetch_sub(1, Ordering::Relaxed);
                    return Seen::Full;
                }
                let mut counts = Counts { highest: 0, came: [0; WORDS], heard_at: now };
                let first = counts.take(count);
                new.insert(counts);
                if first { Seen::First } else { Seen::Again }
            }
        }
    }

    /// Takes a request which is not counted, by the random bytes it says, at `now` (milliseconds).
    pub(crate) fn uncounted(&self, nonce: [u8; NAME_LEN], now: i64) -> Seen {
        let mut shard = self.shard(&nonce, now);
        let until = now + self.forget_after;
        match shard.nonces.entry(nonce) {
            Entry::Occupied(_) => Seen::Again,
            Entry::Vacant(new) => {
                if self.nonces.fetch_add(1, Ordering::Relaxed) >= self.most_nonces {
                    self.nonces.fetch_sub(1, Ordering::Relaxed);
                    return Seen::Full;
                }
                new.insert(until);
                Seen::First
            }
        }
    }

    /// How many sessions, and how many nonces, are remembered.
    #[cfg(test)]
    fn remembered(&self) -> (usize, usize) {
        (self.sessions.load(Ordering::Relaxed), self.nonces.load(Ordering::Relaxed))
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    /// Numbers by chance, the same ones every run (xorshift64*).
    struct Chance(u64);

    impl Chance {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 >> 12;
            self.0 ^= self.0 << 25;
            self.0 ^= self.0 >> 27;
            self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
        }
    }

    const FORGET_AFTER: i64 = 11 * 60 * 1000;

    fn name(of: u64) -> [u8; NAME_LEN] {
        let mut name = [0_u8; NAME_LEN];
        name[..8].copy_from_slice(&of.to_le_bytes());
        name[8..].copy_from_slice(&of.wrapping_mul(0x9e37_79b9_7f4a_7c15).to_be_bytes());
        name
    }

    #[test]
    fn a_count_of_a_session_is_taken_once_in_whatever_order_the_requests_arrive() {
        let replays = Replays::new(FORGET_AFTER);
        let session = name(1);
        let now = 1_000_000;
        // In order, then again : each once.
        for count in 1..=5 {
            assert_eq!(replays.counted(session, count, now), Seen::First, "{count}");
        }
        for count in 1..=5 {
            assert_eq!(replays.counted(session, count, now), Seen::Again, "{count}");
        }
        // Requests of a browser which sends several at once arrive out of order : each is taken, once.
        for count in [9, 7, 10, 6, 8] {
            assert_eq!(replays.counted(session, count, now), Seen::First, "{count}");
            assert_eq!(replays.counted(session, count, now), Seen::Again, "{count}");
        }
        // The count 0 is none : the counts begin at 1.
        assert_eq!(replays.counted(session, 0, now), Seen::Again);
        assert_eq!(replays.counted(name(7), 0, now), Seen::Again);
        // Far ahead, and what is still inside the window behind it.
        assert_eq!(replays.counted(session, 5000, now), Seen::First);
        assert_eq!(replays.counted(session, 5000 - WINDOW + 1, now), Seen::First);
        assert_eq!(replays.counted(session, 5000 - WINDOW + 1, now), Seen::Again);
        // What is further behind than the window is not told apart any more : it is refused, came or not.
        assert_eq!(replays.counted(session, 5000 - WINDOW, now), Seen::Again);
        assert_eq!(replays.counted(session, 11, now), Seen::Again);
        // The largest count there is.
        assert_eq!(replays.counted(session, u64::MAX, now), Seen::First);
        assert_eq!(replays.counted(session, u64::MAX, now), Seen::Again);
        assert_eq!(replays.counted(session, u64::MAX - 1, now), Seen::First);
        // Another session counts for itself.
        assert_eq!(replays.counted(name(2), 3, now), Seen::First);
        assert_eq!(replays.counted(name(2), 3, now), Seen::Again);
        assert_eq!(replays.remembered(), (3, 0));
    }

    /// The window against a list of everything which came : the same answers, for counts by chance which go up
    /// with jumps of every size and come back by as much as the window and more.
    #[test]
    fn the_window_answers_as_a_list_of_every_count_would() {
        for seed in 1..=40_u64 {
            let mut chance = Chance(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
            let mut counts = Counts { highest: 0, came: [0; WORDS], heard_at: 0 };
            let mut came: HashSet<u64> = HashSet::new();
            let mut highest = 0_u64;
            for step in 0..4000 {
                let count = match chance.next() % 10 {
                    // Ahead : the next one, a few further, a word of the window, more than the whole window.
                    0..=3 => highest + 1,
                    4 => highest + 1 + chance.next() % 8,
                    5 => highest + 64 * (1 + chance.next() % 3),
                    6 if chance.next().is_multiple_of(50) => highest + WINDOW + chance.next() % 3000,
                    // Behind : inside the window, at its edge, and out of it.
                    6 | 7 => highest.saturating_sub(chance.next() % 200),
                    8 => highest.saturating_sub(WINDOW - 2 + chance.next() % 4),
                    _ => highest.saturating_sub(chance.next() % (2 * WINDOW)),
                };
                let expected = count > highest || (count > 0 && highest - count < WINDOW && !came.contains(&count));
                let taken = counts.take(count);
                assert_eq!(taken, expected, "seed {seed}, step {step} : count {count} with the highest {highest}");
                if taken {
                    came.insert(count);
                    highest = highest.max(count);
                }
                assert_eq!(counts.highest, highest);
            }
        }
    }

    #[test]
    fn a_request_which_is_not_counted_is_taken_once_by_its_nonce() {
        let replays = Replays::new(FORGET_AFTER);
        assert_eq!(replays.uncounted([1; NAME_LEN], 1_000_000), Seen::First);
        assert_eq!(replays.uncounted([1; NAME_LEN], 1_000_001), Seen::Again);
        assert_eq!(replays.uncounted([2; NAME_LEN], 1_000_002), Seen::First);
        assert_eq!(replays.remembered(), (0, 2));
        // Once a request sent with it would be refused for its time, the nonce goes.
        assert_eq!(replays.uncounted([1; NAME_LEN], 1_000_000 + FORGET_AFTER + SWEEP_EVERY_MS + 1), Seen::First);
        // A session and a nonce of the same bytes are two things.
        assert_eq!(replays.counted([1; NAME_LEN], 1, 1_000_000 + FORGET_AFTER + SWEEP_EVERY_MS + 1), Seen::First);
    }

    #[test]
    fn what_was_not_heard_of_for_long_is_forgotten_and_what_is_heard_of_stays() {
        let replays = Replays::new(FORGET_AFTER);
        let start = 5_000_000;
        // A thousand sessions with one request each, and one which goes on sending.
        for session in 0..1000 {
            assert_eq!(replays.counted(name(session), 1, start), Seen::First);
            assert_eq!(replays.uncounted(name(10_000 + session), start), Seen::First);
        }
        let busy = name(5_000_000);
        let mut count = 0;
        let mut now = start;
        while now < start + FORGET_AFTER + 3 * SWEEP_EVERY_MS {
            count += 1;
            assert_eq!(replays.counted(busy, count, now), Seen::First);
            // Every part is looked at now and then by the requests which fall into it.
            for part in 0..=255_u8 {
                let mut other = [part; NAME_LEN];
                other[1] = 0xee;
                let _ = replays.uncounted(other, now);
            }
            now += 10_000;
        }
        // The session which went on is known with every count it sent ; the others are gone, and so are their
        // requests : one of them sent again now would be refused for its time, long before it is looked for here.
        assert_eq!(replays.counted(busy, 1, now), Seen::Again);
        assert_eq!(replays.counted(busy, count, now), Seen::Again);
        let (sessions, nonces) = replays.remembered();
        assert_eq!(sessions, 1, "the sessions which sent nothing more are forgotten");
        assert!(nonces <= 256 * 8, "{nonces} nonces are remembered");
        assert_eq!(replays.counted(name(3), 1, now), Seen::First);
    }

    #[test]
    fn there_is_room_for_so_many_sessions_and_the_ones_which_are_known_go_on() {
        let replays = Replays::with(FORGET_AFTER, 100, 50);
        let now = 9_000_000;
        for session in 0..100 {
            assert_eq!(replays.counted(name(session), 1, now), Seen::First, "{session}");
        }
        // One more finds no room : nothing of it is remembered, and nothing of the others is given up for it (a
        // request of one of them, caught on its way, would be taken a second time otherwise).
        assert_eq!(replays.counted(name(100), 1, now), Seen::Full);
        assert_eq!(replays.remembered().0, 100);
        for session in 0..100 {
            assert_eq!(replays.counted(name(session), 1, now), Seen::Again, "{session}");
            assert_eq!(replays.counted(name(session), 2, now), Seen::First, "{session}");
        }
        // The same for the nonces.
        for nonce in 0..50 {
            assert_eq!(replays.uncounted(name(1000 + nonce), now), Seen::First);
        }
        assert_eq!(replays.uncounted(name(2000), now), Seen::Full);
        assert_eq!(replays.uncounted(name(1000), now), Seen::Again);
        // There is room again when the ones which sent nothing more are forgotten : every part is looked through by
        // the next request which falls into it.
        let later = now + FORGET_AFTER + SWEEP_EVERY_MS + 1;
        for part in 0..=255_u8 {
            let _ = replays.uncounted([part; NAME_LEN], later);
        }
        assert_eq!(replays.remembered().0, 0);
        assert_eq!(replays.counted(name(100), 1, later), Seen::First);
        assert_eq!(replays.counted(name(0), 1, later), Seen::First, "a session which was forgotten begins again");
    }

    #[test]
    fn requests_which_come_at_the_same_moment_are_each_taken_once() {
        let replays = std::sync::Arc::new(Replays::new(FORGET_AFTER));
        let session = name(77);
        // Eight callers send the same 1,000 requests, which all stay inside the window : each request is taken from
        // one of them, and from one only.
        let taken: Vec<usize> = std::thread::scope(|scope| {
            let threads: Vec<_> = (0..8)
                .map(|_| {
                    let replays = std::sync::Arc::clone(&replays);
                    scope.spawn(move || {
                        (1..=1000).filter(|count| replays.counted(session, *count, 1) == Seen::First).count()
                    })
                })
                .collect();
            threads.into_iter().map(|thread| thread.join().expect("a thread which counts")).collect()
        });
        assert_eq!(taken.iter().sum::<usize>(), 1000, "{taken:?}");
        assert_eq!(replays.remembered(), (1, 0));
    }
}
