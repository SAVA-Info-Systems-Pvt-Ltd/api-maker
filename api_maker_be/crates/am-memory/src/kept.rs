//! Values read from the assets of a program when they are first asked for, kept while they are asked for, and let go
//! once nothing asked for them for [`UNUSED`] : what the pages of the admin panel of a server read (the models of its
//! collections, the declarations of the code editors, the lists of the documentation of the APIs, the table of the fake
//! data) costs no memory to a server whose admin panel is not open, and is read again (some milliseconds) the next time
//! a page asks for it. The state of a process calls [`forget_unused`] every minute.

use std::sync::{Arc, Once};
use std::time::{Duration, Instant};

use parking_lot::Mutex;

/// How long a value nothing asks for is kept.
pub const UNUSED: Duration = Duration::from_secs(10 * 60);

/// A value made when asked for, kept while it is asked for ([`forget_unused`]).
pub struct Kept<T: Send + Sync + 'static> {
    held: Mutex<Option<(Arc<T>, Instant)>>,
    make: fn() -> T,
    listed: Once,
}

impl<T: Send + Sync + 'static> Kept<T> {
    /// A value `make` makes.
    #[must_use]
    pub const fn new(make: fn() -> T) -> Self {
        Self { held: Mutex::new(None), make, listed: Once::new() }
    }

    /// The value : the one kept, else made now. Who asks while it is made waits for it.
    pub fn value(&'static self) -> Arc<T> {
        self.listed.call_once(|| LISTED.lock().push(self));
        let mut held = self.held.lock();
        if let Some((value, used)) = held.as_mut() {
            *used = Instant::now();
            return Arc::clone(value);
        }
        let value = Arc::new((self.make)());
        *held = Some((Arc::clone(&value), Instant::now()));
        value
    }

    /// Whether the value is kept now.
    #[cfg(test)]
    fn is_kept(&self) -> bool {
        self.held.lock().is_some()
    }
}

/// What a value kept can be asked : to go when nothing asked for it since `unused` before `now`.
trait Forget: Send + Sync {
    fn forget_unused(&self, now: Instant, unused: Duration);
}

impl<T: Send + Sync + 'static> Forget for Kept<T> {
    fn forget_unused(&self, now: Instant, unused: Duration) {
        let mut held = self.held.lock();
        if held.as_ref().is_some_and(|(_, used)| now.saturating_duration_since(*used) >= unused) {
            // Who holds it still keeps its copy : it goes with the last one.
            *held = None;
        }
    }
}

/// Every value which was asked for once.
static LISTED: Mutex<Vec<&'static dyn Forget>> = Mutex::new(Vec::new());

/// Lets go of the values nothing asked for since [`UNUSED`] : for a loop of the process, every minute.
pub fn forget_unused() {
    forget_unused_since(Instant::now(), UNUSED);
}

fn forget_unused_since(now: Instant, unused: Duration) {
    let listed: Vec<&'static dyn Forget> = LISTED.lock().clone();
    for kept in listed {
        kept.forget_unused(now, unused);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    static MADE: AtomicUsize = AtomicUsize::new(0);
    static VALUE: Kept<Vec<u8>> = Kept::new(|| {
        MADE.fetch_add(1, Ordering::SeqCst);
        vec![7; 1024]
    });

    #[test]
    fn a_value_is_made_once_while_it_is_asked_for_and_again_after_it_went() {
        let first = VALUE.value();
        let made = MADE.load(Ordering::SeqCst);
        let second = VALUE.value();
        assert!(Arc::ptr_eq(&first, &second));
        assert_eq!(MADE.load(Ordering::SeqCst), made, "kept");
        // Asked for a moment ago : it stays.
        forget_unused_since(Instant::now(), Duration::from_secs(60));
        assert!(VALUE.is_kept());
        // Nothing asked for it for longer than the time : it goes, who holds it keeps it.
        forget_unused_since(Instant::now() + Duration::from_secs(61), Duration::from_secs(60));
        assert!(!VALUE.is_kept());
        assert_eq!(first.len(), 1024);
        let third = VALUE.value();
        assert!(!Arc::ptr_eq(&first, &third), "made again");
        assert_eq!(MADE.load(Ordering::SeqCst), made + 1);
    }
}
