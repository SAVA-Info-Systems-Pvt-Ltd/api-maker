//! Work which goes on after the answer of a request was written : events, messages to web sockets, logs.
//!
//! A caller is not made to wait for it. A request carrying the `x-am-wait-background-tasks` header waits until all
//! of it has settled before it runs, which is how tests look at what an earlier request left behind without
//! sleeping.
//!
//! And the work of the process itself, which goes on for as long as it runs ([`forever`]) : a loop on a clock, a
//! subscription. A panic in such work does not end it.

use std::any::Any;
use std::future::Future;
use std::panic::AssertUnwindSafe;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use futures_util::FutureExt as _;
use tokio::sync::Notify;

/// A request never waits longer than this, whatever the work does.
const MAX_WAIT: Duration = Duration::from_secs(60);

#[derive(Debug, Default)]
struct State {
    pending: AtomicUsize,
    settled: Notify,
}

/// The work started and not finished yet.
#[derive(Debug, Default, Clone)]
pub struct Background {
    state: Arc<State>,
}

struct Running(Arc<State>);

impl Drop for Running {
    fn drop(&mut self) {
        // Also when the task panics : nothing may wait for it for ever.
        if self.0.pending.fetch_sub(1, Ordering::AcqRel) == 1 {
            self.0.settled.notify_waiters();
        }
    }
}

impl Background {
    /// Runs `work` without anyone waiting for it.
    pub fn spawn(&self, work: impl Future<Output = ()> + Send + 'static) {
        self.state.pending.fetch_add(1, Ordering::AcqRel);
        let running = Running(Arc::clone(&self.state));
        tokio::spawn(async move {
            let _running = running;
            work.await;
        });
    }

    /// Runs `work` without anyone waiting for it, after a first step which is taken at once : what `work`
    /// sends first (a command to Redis) is on its way, in its place among everything this process sends
    /// there, when this returns. Work which is only started later can be overtaken by what was asked after
    /// it : an answer kept after the write which should have dropped it would stay.
    pub fn start(&self, work: impl Future<Output = ()> + Send + 'static) {
        let mut work = Box::pin(work);
        let mut context = std::task::Context::from_waker(std::task::Waker::noop());
        if work.as_mut().poll(&mut context).is_pending() {
            self.spawn(work);
        }
    }

    /// How much work is going on.
    #[must_use]
    pub fn pending(&self) -> usize {
        self.state.pending.load(Ordering::Acquire)
    }

    /// Waits until nothing is going on any more. Work can start more work : that is waited for too.
    pub async fn wait_for_all(&self) {
        let wait = async {
            loop {
                let settled = self.state.settled.notified();
                tokio::pin!(settled);
                // Registered before the count is read, so a task which ends in between is not missed.
                settled.as_mut().enable();
                if self.pending() == 0 {
                    return;
                }
                settled.await;
            }
        };
        if tokio::time::timeout(MAX_WAIT, wait).await.is_err() {
            tracing::warn!(pending = self.pending(), "background work did not settle in {MAX_WAIT:?}");
        }
    }
}

/// What a panic said : the words it was raised with (`panic!("…")`, an index out of its list), or that it said none.
#[must_use]
pub fn said(panic: &(dyn Any + Send)) -> String {
    if let Some(words) = panic.downcast_ref::<&'static str>() {
        (*words).to_owned()
    } else if let Some(words) = panic.downcast_ref::<String>() {
        words.clone()
    } else {
        "a panic which says nothing".to_owned()
    }
}

/// The pause before work of the process which panicked starts again : the first one, and the longest. It doubles
/// while the work keeps panicking, and is the first one again for work which went on for [`SETTLED`].
const FIRST_PAUSE: Duration = Duration::from_secs(1);
const LONGEST_PAUSE: Duration = Duration::from_secs(60);
const SETTLED: Duration = Duration::from_secs(300);

/// Starts work of the process which goes on for as long as it runs : `work` makes it, and makes it again when it
/// panicked, after a pause ; the log says so, with `name`. Work which comes back is over : it is not made again.
///
/// A task which panics is gone, and nothing says so : the loop which looks at the schedulers, the beat which tells
/// the other servers this one is there, the subscription which hears that a restart was asked would stop for the
/// rest of the life of the process over one value nobody expected. Here they start again, and what happened is in
/// the log.
pub fn forever<W, F>(name: &'static str, work: W) -> tokio::task::JoinHandle<()>
where
    W: Fn() -> F + Send + 'static,
    F: Future<Output = ()> + Send + 'static,
{
    forever_with(name, FIRST_PAUSE, work)
}

/// [`forever`], with the first pause it starts again after.
fn forever_with<W, F>(name: &'static str, first_pause: Duration, work: W) -> tokio::task::JoinHandle<()>
where
    W: Fn() -> F + Send + 'static,
    F: Future<Output = ()> + Send + 'static,
{
    tokio::spawn(async move {
        let mut pause = first_pause;
        loop {
            let started = tokio::time::Instant::now();
            // Work which panics while it is made is no other than work which panics later.
            let ended = match std::panic::catch_unwind(AssertUnwindSafe(&work)) {
                Ok(made) => AssertUnwindSafe(made).catch_unwind().await,
                Err(panic) => Err(panic),
            };
            let Err(panic) = ended else { return };
            if started.elapsed() >= SETTLED {
                pause = first_pause;
            }
            tracing::error!(work = name, panic = %said(panic.as_ref()), again_in = ?pause, "work of the process panicked : it starts again");
            tokio::time::sleep(pause).await;
            pause = pause.saturating_mul(2).min(LONGEST_PAUSE.max(first_pause));
        }
    })
}

/// A task which ends with who started it : it is stopped when this value goes, however that happens (the end of a
/// function, an error on the way, a panic, a request which is not waited for any more).
#[derive(Debug)]
pub struct Kept(tokio::task::JoinHandle<()>);

impl Kept {
    /// Starts a task which is kept for as long as the value is.
    pub fn spawn(work: impl Future<Output = ()> + Send + 'static) -> Self {
        Self(tokio::spawn(work))
    }

    /// Stops the task, and waits until it has let go of what it held.
    pub async fn stop(mut self) {
        self.0.abort();
        let _ = (&mut self.0).await;
    }
}

impl Drop for Kept {
    fn drop(&mut self) {
        self.0.abort();
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicBool;

    use super::*;

    #[tokio::test]
    async fn work_of_the_process_which_panics_starts_again() {
        // It panics three times, each time another way, then goes on : the fourth time it is there.
        let made = Arc::new(AtomicUsize::new(0));
        let (tell, mut told) = tokio::sync::mpsc::unbounded_channel::<usize>();
        let count = Arc::clone(&made);
        let work = forever_with("a test", Duration::from_millis(1), move || {
            let time = count.fetch_add(1, Ordering::AcqRel) + 1;
            // The first time, while it is made.
            assert!(time != 1, "made badly");
            let tell = tell.clone();
            async move {
                tokio::task::yield_now().await;
                match time {
                    2 => panic!("on purpose"),
                    3 => {
                        let none: Vec<usize> = Vec::new();
                        #[expect(clippy::indexing_slicing, reason = "the panic of this test")]
                        let _ = none[time];
                    }
                    _ => {}
                }
                let _ = tell.send(time);
                std::future::pending::<()>().await;
            }
        });
        assert_eq!(tokio::time::timeout(Duration::from_secs(10), told.recv()).await.expect("in time"), Some(4));
        assert_eq!(made.load(Ordering::Acquire), 4);
        assert!(!work.is_finished(), "it goes on");
        work.abort();
    }

    #[tokio::test]
    async fn work_of_the_process_which_comes_back_is_over() {
        let made = Arc::new(AtomicUsize::new(0));
        let count = Arc::clone(&made);
        let work = forever_with("a test", Duration::from_millis(1), move || {
            count.fetch_add(1, Ordering::AcqRel);
            async {}
        });
        tokio::time::timeout(Duration::from_secs(10), work).await.expect("in time").expect("no panic");
        tokio::time::sleep(Duration::from_millis(20)).await;
        assert_eq!(made.load(Ordering::Acquire), 1, "not made again");
    }

    #[test]
    fn a_panic_says_what_it_was_raised_with() {
        let caught = |work: fn()| std::panic::catch_unwind(work).expect_err("a panic");
        assert_eq!(said(caught(|| panic!("plain words")).as_ref()), "plain words");
        assert_eq!(said(caught(|| panic!("{} words", "made")).as_ref()), "made words");
        assert_eq!(said(caught(|| std::panic::panic_any(7_u8)).as_ref()), "a panic which says nothing");
    }

    #[tokio::test]
    async fn a_kept_task_ends_with_who_keeps_it() {
        let running = Arc::new(AtomicBool::new(false));
        let ended = Arc::new(AtomicBool::new(false));
        struct Ends(Arc<AtomicBool>);
        impl Drop for Ends {
            fn drop(&mut self) {
                self.0.store(true, Ordering::Release);
            }
        }
        let task = |running: &Arc<AtomicBool>, ended: &Arc<AtomicBool>| {
            let (running, ends) = (Arc::clone(running), Ends(Arc::clone(ended)));
            Kept::spawn(async move {
                let _ends = ends;
                running.store(true, Ordering::Release);
                std::future::pending::<()>().await;
            })
        };
        // Stopped : what it held is let go when `stop` is back.
        let kept = task(&running, &ended);
        while !running.load(Ordering::Acquire) {
            tokio::task::yield_now().await;
        }
        kept.stop().await;
        assert!(ended.load(Ordering::Acquire));
        // Dropped, as when who keeps it panics : it ends too.
        ended.store(false, Ordering::Release);
        drop(task(&running, &ended));
        for _ in 0..1000 {
            if ended.load(Ordering::Acquire) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
        assert!(ended.load(Ordering::Acquire));
    }

    #[tokio::test]
    async fn waiting_returns_when_all_work_is_done_including_work_started_by_work() {
        let background = Background::default();
        background.wait_for_all().await; // nothing to wait for.

        let done = Arc::new(AtomicBool::new(false));
        let inner_background = background.clone();
        let inner_done = Arc::clone(&done);
        background.spawn(async move {
            tokio::time::sleep(Duration::from_millis(20)).await;
            let done = Arc::clone(&inner_done);
            inner_background.spawn(async move {
                tokio::time::sleep(Duration::from_millis(20)).await;
                done.store(true, Ordering::Release);
            });
        });
        assert_eq!(background.pending(), 1);
        background.wait_for_all().await;
        assert!(done.load(Ordering::Acquire));
        assert_eq!(background.pending(), 0);
    }

    #[tokio::test]
    async fn work_which_is_started_took_its_first_step_when_start_returns() {
        let background = Background::default();
        // What the work sends first is in the channel when `start` returns, before anything sent afterwards.
        let (sender, mut receiver) = tokio::sync::mpsc::channel::<&str>(4);
        let done = Arc::new(AtomicBool::new(false));
        let (first, finished) = (sender.clone(), Arc::clone(&done));
        background.start(async move {
            first.send("kept").await.expect("taken");
            tokio::time::sleep(Duration::from_millis(20)).await;
            finished.store(true, Ordering::Release);
        });
        sender.send("dropped").await.expect("taken");
        assert_eq!(receiver.recv().await, Some("kept"));
        assert_eq!(receiver.recv().await, Some("dropped"));
        // The rest goes on behind.
        assert!(!done.load(Ordering::Acquire));
        assert_eq!(background.pending(), 1);
        background.wait_for_all().await;
        assert!(done.load(Ordering::Acquire));

        // Work which is over after its first step leaves nothing behind.
        let finished = Arc::new(AtomicBool::new(false));
        let at_once = Arc::clone(&finished);
        background.start(async move { at_once.store(true, Ordering::Release) });
        assert!(finished.load(Ordering::Acquire));
        assert_eq!(background.pending(), 0);
    }

    #[tokio::test]
    async fn work_which_panics_does_not_leave_anyone_waiting() {
        let background = Background::default();
        background.spawn(async {
            panic!("on purpose");
        });
        background.wait_for_all().await;
        assert_eq!(background.pending(), 0);
    }
}
