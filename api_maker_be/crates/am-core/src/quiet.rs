//! What a process gives back to the system after a minute in which it had almost nothing to do : a server between its
//! requests, the agent of a sandbox between its runs.
//!
//! Once a minute ([`Minutes::look`], from the loop of the state of the process), when the process used less than
//! [`QUIET`] of processor time in the minute : what the allocator of C holds free, and, on each thread of the runtime
//! the next time it parks, what the allocator of Rust holds free for it ([`thread_parked`]). The pages of the code and of
//! the read-only data of its program and libraries (Linux : what ran at the start, the migrations, the pages of the
//! admin panel…) go at the first quiet minute, then at most once in [`FORGET_EVERY`] : what the process runs every few
//! seconds by itself (its heartbeat, its clocks) maps its pages again at once, and a server which answers now and then
//! runs its next request on pages it maps again (minor faults : some hundreds of microseconds) only once in a while. A
//! busy process is never disturbed.

use std::cell::Cell;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// The processor time in a minute below which the process is quiet : half a percent of one core. An idle server uses
/// a few milliseconds a minute (its clocks, its connections to Redis) ; one which answers a request every second, some
/// tens.
pub const QUIET: Duration = Duration::from_millis(300);

/// How often the pages of code are forgotten at most, after the first time.
pub const FORGET_EVERY: Duration = Duration::from_secs(10 * 60);

/// The rounds of giving back : each thread of the runtime gives back what its allocator holds free the next time it
/// parks after a new round.
static ROUND: AtomicU64 = AtomicU64::new(0);

thread_local! {
    /// The last round this thread gave back in.
    static GIVEN: Cell<u64> = const { Cell::new(0) };
}

/// The looks at the minutes of a process.
#[derive(Debug, Default)]
pub struct Minutes {
    /// The processor time of the process at the last look : `None` before the first one.
    used: Option<Duration>,
    /// When the pages of code were last forgotten : `None` before the first time.
    forgotten: Option<Instant>,
}

impl Minutes {
    /// Looks at the minute since the last look : when the process was quiet in it, gives back what it holds and does not
    /// use. The first look only starts the count. Whether it gave back.
    pub fn look(&mut self) -> bool {
        let quiet = processor_time().is_some_and(|now| self.was_quiet(now));
        if quiet {
            give_back(self.forgets_code(Instant::now()));
        }
        quiet
    }

    /// Whether the pages of code go now (`now`) : the first time, then once in [`FORGET_EVERY`].
    fn forgets_code(&mut self, now: Instant) -> bool {
        let forgets = self.forgotten.is_none_or(|at| now.saturating_duration_since(at) >= FORGET_EVERY);
        if forgets {
            self.forgotten = Some(now);
        }
        forgets
    }

    /// Whether the minute up to `now` (the processor time of the process) was quiet, and the count started again.
    fn was_quiet(&mut self, now: Duration) -> bool {
        let quiet = self.used.is_some_and(|before| now.saturating_sub(before) < QUIET);
        self.used = Some(now);
        quiet
    }
}

/// Gives back now what the process holds and does not use (see the module), with the pages of its code when `code`.
pub fn give_back(code: bool) {
    ROUND.fetch_add(1, Ordering::Relaxed);
    am_memory::give_back_c();
    let code = if code { am_memory::forget_code() } else { 0 };
    thread_parked();
    tracing::debug!(code_kb = code, "quiet : the memory the process does not use is given back");
}

/// What the runtime calls each time it parks one of its threads : once after each round of [`give_back`], what the
/// allocator of Rust holds free for the thread goes back to the system (a read of a number otherwise).
pub fn thread_parked() {
    let round = ROUND.load(Ordering::Relaxed);
    GIVEN.with(|given| {
        if given.get() != round {
            given.set(round);
            am_memory::collect_this_thread();
        }
    });
}

/// The processor time the process used since it started, all its threads.
#[cfg(unix)]
fn processor_time() -> Option<Duration> {
    let time = rustix::time::clock_gettime(rustix::time::ClockId::ProcessCPUTime);
    Some(Duration::new(u64::try_from(time.tv_sec).ok()?, u32::try_from(time.tv_nsec).ok()?))
}

/// The processor time of the threads of the runtime (Windows : no clock of the process here).
#[cfg(not(unix))]
fn processor_time() -> Option<Duration> {
    let metrics = tokio::runtime::Handle::try_current().ok()?.metrics();
    Some((0..metrics.num_workers()).map(|worker| metrics.worker_total_busy_duration(worker)).sum())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_look_only_starts_the_count_and_only_a_minute_with_little_work_is_quiet() {
        let mut minutes = Minutes::default();
        let at = |seconds: f64| Duration::from_secs_f64(seconds);
        assert!(!minutes.was_quiet(at(12.0)), "the first look");
        assert!(minutes.was_quiet(at(12.1)), "100 ms in a minute");
        assert!(!minutes.was_quiet(at(12.5)), "400 ms");
        assert!(!minutes.was_quiet(at(12.8)), "300 ms : not less than the quiet time");
        assert!(minutes.was_quiet(at(12.8)), "nothing");
        if cfg!(unix) {
            assert!(processor_time().is_some_and(|used| used > Duration::ZERO), "the clock of the process");
        }
    }

    #[test]
    fn the_code_goes_at_the_first_quiet_minute_then_once_in_ten_minutes() {
        let mut minutes = Minutes::default();
        let start = Instant::now();
        let at = |seconds: u64| start + Duration::from_secs(seconds);
        assert!(minutes.forgets_code(at(120)), "the first quiet minute");
        assert!(!minutes.forgets_code(at(180)));
        assert!(!minutes.forgets_code(at(120 + 599)));
        assert!(minutes.forgets_code(at(120 + 600)), "ten minutes later");
        assert!(!minutes.forgets_code(at(120 + 660)));
    }

    #[test]
    fn a_round_gives_back_and_each_thread_collects_once_after_it() {
        give_back(true);
        let round = ROUND.load(Ordering::Relaxed);
        GIVEN.with(|given| assert!(given.get() >= round, "the thread which gave back collected"));
        // Another thread collects the next time it parks, once a round.
        std::thread::spawn(move || {
            GIVEN.with(|given| assert!(given.get() < round));
            thread_parked();
            GIVEN.with(|given| assert!(given.get() >= round));
            let after = GIVEN.with(Cell::get);
            thread_parked();
            GIVEN.with(|given| assert!(given.get() >= after));
        })
        .join()
        .expect("collected");
    }
}
