//! Room on the stack for a walk which goes deep.
//!
//! What a caller sends nests up to 512 deep (lists in lists, conditions in conditions : JSON is read no deeper,
//! [`am_value::json::MAX_DEPTH`]), and what walks it takes a piece of the stack for every level. The threads which
//! answer requests have a stack for that ([`crate::WORKER_STACK`]). Any other thread has what a thread has unless it
//! is told (2 MiB : a thread of its own of an agent, of a test, of what blocks), and the end of a stack ends the
//! process : it is no panic, nothing catches it.
//!
//! So a walk which could end a stack does not rely on the thread it began on. Down to [`HERE`] levels it goes on
//! where it is, as nearly every walk does : nobody writes conditions that deep. At that level it goes on on a thread
//! of its own, with the stack of a worker, which has room for all the levels there can be below ([`at`]).

/// The levels a walk goes down on the thread which began it.
pub(crate) const HERE: usize = 64;

/// Runs the part of a walk which is `depth` levels down : where it is, but at the level [`HERE`], where it is run
/// on a thread of its own with the stack of a worker. The thread which asked waits for it, so what the walk borrows
/// is lent to it.
///
/// # Errors
///
/// When the system gives no thread for it.
pub(crate) fn at<T: Send>(depth: usize, work: impl FnOnce() -> T + Send) -> std::io::Result<T> {
    if depth != HERE {
        return Ok(work());
    }
    std::thread::scope(|scope| {
        let thread = std::thread::Builder::new()
            .name("am-deep-walk".to_owned())
            .stack_size(crate::WORKER_STACK)
            .spawn_scoped(scope, work)?;
        // A panic of the walk is the panic of who asked for it.
        Ok(thread.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic)))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A walk which takes a piece of the stack at every level : how deep it went, and the thread of its last level.
    fn walk(depth: usize, levels: usize) -> (usize, Option<String>) {
        let piece = std::hint::black_box([depth as u8; 4096]);
        if depth == levels {
            return (usize::from(piece[0]), std::thread::current().name().map(str::to_owned));
        }
        at(depth + 1, || walk(depth + 1, levels)).expect("a thread")
    }

    #[test]
    fn a_walk_goes_on_where_it_is_until_it_is_deep_and_then_where_there_is_room() {
        let on_a_small_stack = |levels: usize| {
            std::thread::Builder::new()
                .name("small".to_owned())
                .stack_size(2 << 20)
                .spawn(move || walk(0, levels))
                .expect("a thread")
                .join()
                .expect("no panic")
        };
        // A walk as deep as nearly every one stays on its thread.
        assert_eq!(on_a_small_stack(HERE - 1).1.as_deref(), Some("small"));
        // A deep one (more stack than the thread has, three times over) goes on on a thread of its own.
        let (reached, thread) = on_a_small_stack(500);
        assert_eq!(reached, 500 % 256);
        assert_eq!(thread.as_deref(), Some("am-deep-walk"));
        // What the walk borrows is lent to that thread, and what it gives comes back.
        let mut seen = Vec::new();
        let given = at(HERE, || {
            seen.push(std::thread::current().name().map(str::to_owned));
            7
        });
        assert_eq!(given.ok(), Some(7));
        assert_eq!(seen, [Some("am-deep-walk".to_owned())]);
        let here = at(HERE + 1, || std::thread::current().id()).expect("run");
        assert_eq!(here, std::thread::current().id());
    }

    #[test]
    fn a_panic_of_a_deep_walk_is_the_panic_of_who_asked_for_it() {
        let caught = std::panic::catch_unwind(|| at(HERE, || panic!("the walk failed")));
        let panic = caught.expect_err("the panic comes through");
        assert_eq!(panic.downcast_ref::<&str>().copied(), Some("the walk failed"));
    }
}
