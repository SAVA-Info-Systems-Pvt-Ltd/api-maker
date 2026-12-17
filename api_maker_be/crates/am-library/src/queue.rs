//! Answers kept until the language takes them : what a client gets when it neither waits for an answer on the thread
//! which asked (`…_wait`) nor gives a function to be called with it (`done`).
//!
//! - a thread of the language waits for the next answer ([`Queue::take`]) : Go, the JVM, asyncio on Windows ;
//! - an event loop watches a descriptor which is readable while answers wait ([`Queue::signal`]) and takes them all
//!   ([`Queue::poll`] until there is none) : asyncio of Python on Unix. Under load one turn of the loop takes many.
//!
//! Nothing of the language is ever called from a thread of the engine : a runtime which must not be entered from a
//! thread it did not make (Python's, while it ends) never is.

use std::collections::VecDeque;
#[cfg(unix)]
use std::io::{PipeReader, PipeWriter, Read as _, Write as _};
use std::time::{Duration, Instant};

use parking_lot::{Condvar, Mutex};

#[derive(Default)]
struct Waiting {
    answers: VecDeque<(u64, Vec<u8>)>,
    /// The queue was closed : nothing is kept any more, every taker goes.
    closed: bool,
    /// The descriptor of the signal holds its byte.
    #[cfg(unix)]
    signalled: bool,
}

/// The answers which wait for a client.
pub struct Queue {
    waiting: Mutex<Waiting>,
    arrived: Condvar,
    /// A pipe which holds one byte while answers wait : what an event loop watches.
    #[cfg(unix)]
    signal: Option<(PipeReader, PipeWriter)>,
}

impl std::fmt::Debug for Queue {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let waiting = self.waiting.lock();
        formatter
            .debug_struct("Queue")
            .field("answers", &waiting.answers.len())
            .field("closed", &waiting.closed)
            .finish_non_exhaustive()
    }
}

impl Default for Queue {
    fn default() -> Self {
        Self::new()
    }
}

impl Queue {
    /// An empty queue. On Unix it has its signal : a pipe of the system (none when the system gives none, and
    /// [`Queue::signal`] says so).
    #[must_use]
    pub fn new() -> Self {
        Self {
            waiting: Mutex::new(Waiting::default()),
            arrived: Condvar::new(),
            #[cfg(unix)]
            signal: std::io::pipe().ok().and_then(|(reader, writer)| {
                // The loop reads it when it is told to, and the engine writes it once : neither ever waits on it.
                set_nonblocking(&reader).ok()?;
                set_nonblocking(&writer).ok()?;
                Some((reader, writer))
            }),
        }
    }

    /// Keeps an answer for the client : a thread which waits for one is woken, the signal is raised.
    pub fn put(&self, id: u64, answer: Vec<u8>) {
        let mut waiting = self.waiting.lock();
        if waiting.closed {
            return;
        }
        waiting.answers.push_back((id, answer));
        #[cfg(unix)]
        if !waiting.signalled
            && let Some((_, writer)) = &self.signal
        {
            waiting.signalled = (&*writer).write(&[1]).is_ok_and(|written| written == 1);
        }
        drop(waiting);
        self.arrived.notify_one();
    }

    /// The next answer, waited for at most `patience` : `None` when none came in that time, or the queue is closed.
    pub fn take(&self, patience: Duration) -> Option<(u64, Vec<u8>)> {
        let until = Instant::now() + patience;
        let mut waiting = self.waiting.lock();
        loop {
            if let Some(answer) = self.first(&mut waiting) {
                return Some(answer);
            }
            if waiting.closed || self.arrived.wait_until(&mut waiting, until).timed_out() {
                return self.first(&mut waiting);
            }
        }
    }

    /// The next answer when one waits : `None` when none does.
    pub fn poll(&self) -> Option<(u64, Vec<u8>)> {
        let mut waiting = self.waiting.lock();
        self.first(&mut waiting)
    }

    /// The first answer which waits ; the signal goes down with the last one.
    fn first(&self, waiting: &mut Waiting) -> Option<(u64, Vec<u8>)> {
        let answer = waiting.answers.pop_front();
        #[cfg(unix)]
        if waiting.answers.is_empty() && waiting.signalled {
            if let Some((reader, _)) = &self.signal {
                let mut byte = [0_u8; 8];
                let _ = (&*reader).read(&mut byte);
            }
            waiting.signalled = false;
        }
        answer
    }

    /// The descriptor which is readable while answers wait (Unix) : `-1` where there is none.
    #[must_use]
    pub fn signal(&self) -> i32 {
        #[cfg(unix)]
        {
            use std::os::fd::AsRawFd as _;
            self.signal.as_ref().map_or(-1, |(reader, _)| reader.as_raw_fd())
        }
        #[cfg(not(unix))]
        {
            -1
        }
    }

    /// Nothing is kept any more : the answers which wait are let go, the threads which wait go, empty-handed.
    pub fn close(&self) {
        let mut waiting = self.waiting.lock();
        waiting.closed = true;
        waiting.answers.clear();
        drop(waiting);
        self.arrived.notify_all();
    }
}

#[cfg(unix)]
fn set_nonblocking(end: &impl std::os::fd::AsRawFd) -> std::io::Result<()> {
    let fd = end.as_raw_fd();
    // SAFETY: a descriptor this queue owns, open for as long as the queue is.
    let flags = unsafe { libc::fcntl(fd, libc::F_GETFL) };
    if flags < 0 {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: as above.
    if unsafe { libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK) } < 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;

    #[test]
    fn answers_are_taken_in_the_order_they_came() {
        let queue = Queue::new();
        assert_eq!(queue.poll(), None);
        queue.put(1, b"one".to_vec());
        queue.put(2, b"two".to_vec());
        assert_eq!(queue.take(Duration::ZERO), Some((1, b"one".to_vec())));
        assert_eq!(queue.poll(), Some((2, b"two".to_vec())));
        assert_eq!(queue.take(Duration::from_millis(10)), None, "nothing came in time");
    }

    #[test]
    fn a_thread_which_waits_is_woken_by_the_answer() {
        let queue = Arc::new(Queue::new());
        let waiter = {
            let queue = Arc::clone(&queue);
            std::thread::spawn(move || queue.take(Duration::from_secs(10)))
        };
        std::thread::sleep(Duration::from_millis(30));
        queue.put(7, b"seven".to_vec());
        assert_eq!(waiter.join().ok().flatten(), Some((7, b"seven".to_vec())));
    }

    #[test]
    fn a_closed_queue_lets_its_takers_go_and_keeps_nothing() {
        let queue = Arc::new(Queue::new());
        let waiter = {
            let queue = Arc::clone(&queue);
            std::thread::spawn(move || queue.take(Duration::from_secs(10)))
        };
        std::thread::sleep(Duration::from_millis(30));
        queue.close();
        assert_eq!(waiter.join().ok().flatten(), None);
        queue.put(1, b"late".to_vec());
        assert_eq!(queue.poll(), None);
    }

    #[cfg(unix)]
    #[test]
    fn the_signal_is_readable_while_answers_wait() {
        let readable = |queue: &Queue| {
            let mut watched = libc::pollfd { fd: queue.signal(), events: libc::POLLIN, revents: 0 };
            // SAFETY: one descriptor of the queue, watched for no time at all.
            let ready = unsafe { libc::poll(&raw mut watched, 1, 0) };
            ready == 1 && watched.revents & libc::POLLIN != 0
        };
        let queue = Queue::new();
        assert!(queue.signal() >= 0);
        assert!(!readable(&queue));
        queue.put(1, Vec::new());
        queue.put(2, Vec::new());
        assert!(readable(&queue), "raised by the first answer");
        assert!(queue.poll().is_some());
        assert!(readable(&queue), "one answer still waits");
        assert!(queue.poll().is_some());
        assert!(!readable(&queue), "down with the last one");
        queue.put(3, Vec::new());
        assert!(readable(&queue), "raised again");
    }
}
