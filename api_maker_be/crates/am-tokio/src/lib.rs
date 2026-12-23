//! tokio as it is, but for [`spawn`] : am-core names this crate `tokio` (its Cargo.toml).
//!
//! `tokio::spawn` is compiled again for each future it is given : the scheduling of a task, with the whole body of that
//! future and of all it awaits, in one unit of the compiler for all the tasks of a crate, whatever module starts them.
//! am-core starts tasks in some 250 places : a change of what any of them runs compiled that whole unit again. The type of
//! a future ends here instead, behind `dyn Future` : the future is compiled in the module which starts it, and the
//! scheduling once for each type a task gives.

use std::future::Future;
use std::pin::Pin;

pub use tokio::*;

/// `tokio::spawn`, for a future on the heap (tokio allocates the task itself anyway).
// Always inlined : else the future is compiled with this function, not with the one which starts the task.
#[expect(clippy::inline_always, reason = "it is what this function is for")]
#[inline(always)]
#[track_caller]
pub fn spawn<F>(future: F) -> task::JoinHandle<F::Output>
where
    F: Future + Send + 'static,
    F::Output: Send + 'static,
{
    let future: Pin<Box<dyn Future<Output = F::Output> + Send>> = Box::pin(future);
    tokio::spawn(future)
}

#[cfg(test)]
mod tests {
    use super as tokio;

    #[tokio::test]
    async fn a_task_gives_what_its_future_gives() {
        assert_eq!(tokio::spawn(async { 7 }).await.expect("it ended"), 7);
        let ended = tokio::spawn(async { panic!("it stopped") }).await;
        assert!(ended.is_err_and(|error| error.is_panic()));
    }
}
