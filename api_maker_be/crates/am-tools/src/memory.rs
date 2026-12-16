//! Memory the allocator of C holds free, given back to the system.
//!
//! QuickJS takes its memory from the allocator of C. When a library (quicktype, postman) is let go, that
//! memory is free but the allocator keeps it : glibc keeps the heap of the thread which used it (some 35 MB of a server
//! for as long as it ran), macOS gives free pages back only when the machine runs short. The allocator of the program
//! (mimalloc) would give it back by itself, but takes a quarter more for QuickJS while it runs, and its memory is the
//! one the kernel may fill again with huge pages.

/// Gives back to the system what the allocator of C holds free : once, after a library was let go. It takes a few
/// milliseconds, on the thread which calls it.
pub(crate) fn give_back() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    sys::trim();
    #[cfg(target_os = "macos")]
    sys::relieve();
}

#[cfg(any(all(target_os = "linux", target_env = "gnu"), target_os = "macos"))]
#[allow(unsafe_code, reason = "one call of the C library the standard library does not offer")]
mod sys {
    /// `malloc_trim(0)` of glibc : the free memory of every heap of the process goes back to the system.
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    pub(super) fn trim() {
        unsafe extern "C" {
            fn malloc_trim(pad: usize) -> std::ffi::c_int;
        }
        // SAFETY: `malloc_trim` is given a number and reads nothing of the caller ; it locks each heap it trims.
        unsafe { malloc_trim(0) };
    }

    /// `malloc_zone_pressure_relief(NULL, 0)` of macOS : every zone gives back all it can.
    #[cfg(target_os = "macos")]
    pub(super) fn relieve() {
        unsafe extern "C" {
            fn malloc_zone_pressure_relief(zone: *mut std::ffi::c_void, goal: usize) -> usize;
        }
        // SAFETY: a null zone is every zone of the process, and a goal of 0 is all a zone can give back.
        unsafe { malloc_zone_pressure_relief(std::ptr::null_mut(), 0) };
    }
}

#[cfg(test)]
mod tests {
    /// Giving back is safe at any time, from any thread, as often as it is asked.
    #[test]
    fn what_is_free_is_given_back_at_any_time() {
        let kept: Vec<Vec<u8>> = (0..64).map(|size| vec![7; size * 1024]).collect();
        drop(kept);
        let threads: Vec<_> = (0..4).map(|_| std::thread::spawn(super::give_back)).collect();
        super::give_back();
        for thread in threads {
            thread.join().expect("given back");
        }
    }
}
