//! [`Shared`] : a value every thread may read, which the compiler is told once, where it is made.
//!
//! Whether a struct may go to another thread follows from its fields, and from theirs. The compiler works it out wherever
//! it is asked : in each `async fn` which holds a reference to that struct while it waits. Nearly every one of am-core
//! holds its `App`, so one field more in any part of it had almost the whole crate checked again, for the answer of
//! before. The question ends at a [`Shared`] : it can only be made of what may be shared, so it may be, whatever is in it.

use std::fmt;
use std::ops::Deref;

/// A value which may go to another thread and be read by several at a time. It is read as the value itself.
pub struct Shared<T>(T);

impl<T: Send + Sync> Shared<T> {
    /// `value`, which nothing but reads from now on. One which may not be shared does not compile :
    ///
    /// ```compile_fail
    /// let _ = am_shared::Shared::new(std::rc::Rc::new(1));
    /// ```
    #[inline]
    pub const fn new(value: T) -> Self {
        Self(value)
    }
}

// SAFETY : `new` is the one way to a `Shared<T>`, and takes only a `T` which is `Send`.
#[allow(unsafe_code, reason = "said here for any T : new asked for it")]
unsafe impl<T> Send for Shared<T> {}

// SAFETY : `new` takes only a `T` which is `Sync`, and nothing but a `&T` is given out.
#[allow(unsafe_code, reason = "said here for any T : new asked for it")]
unsafe impl<T> Sync for Shared<T> {}

impl<T> Deref for Shared<T> {
    type Target = T;

    #[inline]
    fn deref(&self) -> &T {
        &self.0
    }
}

impl<T: fmt::Debug> fmt::Debug for Shared<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

#[cfg(test)]
mod tests {
    use super::Shared;

    #[test]
    fn it_is_read_as_what_it_holds_from_any_thread() {
        let words = Shared::new(vec!["one", "two"]);
        let counted = std::thread::scope(|scope| scope.spawn(|| words.len()).join().expect("it ended"));
        assert_eq!((counted, words.first(), format!("{words:?}")), (2, Some(&"one"), r#"["one", "two"]"#.to_owned()));
    }

    #[test]
    fn whatever_it_holds_it_may_be_shared() {
        fn shared<T: Send + Sync>() {}
        fn any<T>() {
            shared::<Shared<T>>();
        }
        any::<u8>();
    }
}
