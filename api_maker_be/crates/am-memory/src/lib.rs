//! Memory a process of API Maker holds and does not use, given back to the system.
//!
//! - What the allocator of C holds free ([`give_back_c`]) : SQLite, QuickJS, the compressors and the libraries of the
//!   system take their memory there. glibc keeps the free memory of the heap of each thread, macOS gives free pages
//!   back only when the machine runs short.
//! - What the allocator of Rust (mimalloc) holds free ([`collect_this_thread`]) : a thread keeps the pages it freed for
//!   its next allocations.
//! - Values read from the assets of the program, kept only while they are used ([`kept`]).
//! - The pages of the code and of the read-only data of the program and of its libraries ([`forget_code`], Linux) : the
//!   kernel counts in the memory of a process (its RSS) every page of its files it ever ran or read, for as long as the
//!   machine does not run short. A server runs most of its code rarely (its start, the migrations, the pages of the
//!   admin panel) : a page forgotten stays in the cache of the system, and the next run of its code maps it again (a
//!   minor fault, the disk is not read).

pub mod kept;

/// Gives back to the system what the allocator of C holds free. It takes a few milliseconds, on the thread which calls
/// it : for a moment where nothing waits for that thread.
pub fn give_back_c() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    sys::trim();
    #[cfg(target_os = "macos")]
    sys::relieve();
}

/// Gives back to the system the pages the allocator of Rust (mimalloc) holds free for this thread, and the free pages
/// of its arenas. Each thread keeps its own : the pages of the thread which calls it go.
pub fn collect_this_thread() {
    sys::collect();
}

/// Unmaps the pages of code and of read-only data of the files of the process (its program, its libraries) which
/// nothing wrote : the kilobytes of them which were mapped. They stay in the cache of the system, and a page runs again
/// as soon as it is needed. Linux only (0 elsewhere : macOS and Windows count no page of a file which nothing wrote in
/// the memory a process is said to use).
#[must_use]
pub fn forget_code() -> u64 {
    #[cfg(target_os = "linux")]
    {
        let Ok(smaps) = std::fs::read_to_string("/proc/self/smaps") else { return 0 };
        clean_regions(&smaps)
            .iter()
            .filter(|region| sys::forget(region.start, region.end))
            .map(|region| region.kilobytes)
            .sum()
    }
    #[cfg(not(target_os = "linux"))]
    0
}

/// A mapping of a file which can be forgotten.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(not(any(test, target_os = "linux")), allow(dead_code, reason = "read on Linux and by the tests"))]
struct Region {
    start: usize,
    end: usize,
    /// The kilobytes of it which are mapped (`Rss`).
    kilobytes: u64,
}

/// The mappings of `smaps` (the text of `/proc/<pid>/smaps`) which can be forgotten : mappings of a file, read-only and
/// private, of which no page was written (none is anonymous or dirty : what the dynamic linker relocated, what a
/// debugger wrote), nor locked, and which map something.
#[cfg_attr(not(any(test, target_os = "linux")), allow(dead_code, reason = "read on Linux and by the tests"))]
fn clean_regions(smaps: &str) -> Vec<Region> {
    let mut regions = Vec::new();
    // The mapping being read, while it can still be forgotten.
    let mut current: Option<Region> = None;
    for line in smaps.lines() {
        if let Some((range, rest)) = line.split_once(' ')
            && let Some((start, end)) = range.split_once('-')
            && let (Ok(start), Ok(end)) = (usize::from_str_radix(start, 16), usize::from_str_radix(end, 16))
        {
            regions.extend(current.take().filter(|region| region.kilobytes > 0));
            current = of_file_read_only(rest).then_some(Region { start, end, kilobytes: 0 });
            continue;
        }
        let Some(region) = current.as_mut() else { continue };
        let Some((name, value)) = line.split_once(':') else { continue };
        let value = value.trim();
        if name == "VmFlags" {
            // Locked, a mapping of input and output, of raw pages : none is forgotten.
            if value.split_whitespace().any(|flag| matches!(flag, "lo" | "io" | "pf")) {
                current = None;
            }
            continue;
        }
        let kilobytes = value.strip_suffix(" kB").and_then(|number| number.trim().parse::<u64>().ok()).unwrap_or(0);
        match name {
            "Rss" => region.kilobytes = kilobytes,
            "Anonymous" | "Private_Dirty" | "Shared_Dirty" | "Locked" | "AnonHugePages" if kilobytes > 0 => {
                current = None;
            }
            _ => {}
        }
    }
    regions.extend(current.filter(|region| region.kilobytes > 0));
    regions
}

/// Whether the rest of the first line of a mapping (`r-xp 00000000 08:02 173521  /usr/bin/x`) is a private mapping
/// of a file which can not be written.
#[cfg_attr(not(any(test, target_os = "linux")), allow(dead_code, reason = "read on Linux and by the tests"))]
fn of_file_read_only(rest: &str) -> bool {
    let mut fields = rest.split_whitespace();
    let (Some(permissions), Some(_offset), Some(_device), Some(inode)) =
        (fields.next(), fields.next(), fields.next(), fields.next())
    else {
        return false;
    };
    let path = fields.collect::<Vec<_>>().join(" ");
    let permissions = permissions.as_bytes();
    permissions.len() == 4
        && permissions[0] == b'r'
        && permissions[1] == b'-'
        && permissions[3] == b'p'
        && inode != "0"
        && path.starts_with('/')
}

// The library of mimalloc is linked with this crate, whatever the allocator of the program : `mi_collect` is its.
use libmimalloc_sys as _;

#[allow(unsafe_code, reason = "calls of the C libraries the standard library does not offer")]
mod sys {
    /// `mi_collect(true)` : the pages this thread holds free go back to mimalloc, and its free pages to the system.
    pub(super) fn collect() {
        unsafe extern "C" {
            fn mi_collect(force: bool);
        }
        // SAFETY: `mi_collect` takes no pointer : it works on the heap of the calling thread (and the free pages of the
        // arenas), at any time.
        unsafe { mi_collect(true) };
    }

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

    /// `madvise(MADV_DONTNEED)` of a mapping : whether it was done.
    #[cfg(target_os = "linux")]
    pub(super) fn forget(start: usize, end: usize) -> bool {
        // SAFETY: the range is a whole mapping of a file, private, read-only, of which no page was written
        // (`clean_regions`) : without its pages, every read of it maps the same bytes again from the file. Nothing of
        // it can be written in the meantime : it is not writable. A range which is no mapping any more is refused
        // (an error), and nothing is done.
        unsafe { libc::madvise(start as *mut libc::c_void, end - start, libc::MADV_DONTNEED) == 0 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SMAPS: &str = "\
5581c0000000-5581c4800000 r-xp 00000000 fd:01 1234                       /opt/api-maker/api_maker_be
Size:              73728 kB
Rss:               31820 kB
Pss:               31820 kB
Shared_Clean:          0 kB
Shared_Dirty:          0 kB
Private_Clean:     31820 kB
Private_Dirty:         0 kB
Anonymous:             0 kB
AnonHugePages:         0 kB
Locked:                0 kB
VmFlags: rd ex mr mw me dw sd
5581c4800000-5581c4a8b000 r--p 04800000 fd:01 1234                       /opt/api-maker/api_maker_be
Size:               2604 kB
Rss:                2592 kB
Private_Dirty:      2588 kB
Anonymous:          2588 kB
VmFlags: rd mr mw me dw ac sd
5581c4a8b000-5581c4a9c000 rw-p 04a8b000 fd:01 1234                       /opt/api-maker/api_maker_be
Size:                 68 kB
Rss:                  68 kB
Anonymous:            68 kB
VmFlags: rd wr mr mw me dw ac sd
7f0000000000-7f0040000000 rw-p 00000000 00:00 0
Size:            1048576 kB
Rss:               17868 kB
Anonymous:         17868 kB
VmFlags: rd wr mr mw me ac sd
7f1000000000-7f1000187000 r-xp 00026000 fd:01 99                         /usr/lib/aarch64-linux-gnu/libc.so.6
Size:               1564 kB
Rss:                1344 kB
Private_Dirty:         0 kB
Anonymous:             0 kB
VmFlags: rd ex mr mw me sd
7f2000000000-7f2000010000 r--p 00000000 fd:01 77                         /opt/data/a file with spaces.bin
Size:                 64 kB
Rss:                  64 kB
Locked:               64 kB
VmFlags: rd mr mw me lo sd
7f3000000000-7f3000010000 r--s 00000000 fd:01 78                         /data/api_maker.db-shm
Size:                 64 kB
Rss:                  32 kB
Anonymous:             0 kB
VmFlags: rd sh mr mw me ms sd
7f4000000000-7f4000010000 r--p 00000000 fd:01 79                         /usr/lib/locale/C.utf8/LC_CTYPE
Size:                 64 kB
Rss:                   0 kB
VmFlags: rd mr mw me sd
7fff00000000-7fff00002000 r-xp 00000000 00:00 0                          [vdso]
Size:                  8 kB
Rss:                   4 kB
VmFlags: rd ex mr mw me de sd
";

    #[test]
    fn only_the_clean_read_only_mappings_of_files_which_map_something_are_forgotten() {
        assert_eq!(
            clean_regions(SMAPS),
            vec![
                Region { start: 0x5581_c000_0000, end: 0x5581_c480_0000, kilobytes: 31_820 },
                Region { start: 0x7f10_0000_0000, end: 0x7f10_0018_7000, kilobytes: 1_344 },
            ]
        );
    }

    #[test]
    fn a_mapping_is_known_by_its_permissions_its_inode_and_its_path() {
        assert!(of_file_read_only("r-xp 00000000 fd:01 1234   /opt/api-maker/api_maker_be"));
        assert!(of_file_read_only("r--p 00000000 fd:01 1234   /opt/a folder/with spaces (deleted)"));
        assert!(!of_file_read_only("rw-p 00000000 fd:01 1234   /opt/api-maker/api_maker_be"));
        assert!(!of_file_read_only("r--s 00000000 fd:01 1234   /data/api_maker.db-shm"));
        assert!(!of_file_read_only("r-xp 00000000 00:00 0      [vdso]"));
        assert!(!of_file_read_only("rw-p 00000000 00:00 0"));
        assert!(!of_file_read_only("r-xp"));
    }

    /// Giving back is safe at any time, from any thread, as often as it is asked.
    #[test]
    fn what_is_free_is_given_back_at_any_time_from_any_thread() {
        let kept: Vec<Vec<u8>> = (0..64).map(|size| vec![7; size * 1024]).collect();
        drop(kept);
        let threads: Vec<_> = (0..4)
            .map(|_| {
                std::thread::spawn(|| {
                    give_back_c();
                    collect_this_thread();
                })
            })
            .collect();
        give_back_c();
        collect_this_thread();
        for thread in threads {
            thread.join().expect("given back");
        }
    }

    /// The code of the process runs on after its pages are forgotten, and what was read of them reads the same.
    #[test]
    fn the_code_runs_on_and_the_data_reads_the_same_once_forgotten() {
        static TABLE: [u64; 8192] = {
            let mut table = [0_u64; 8192];
            let mut at = 0;
            while at < table.len() {
                table[at] = (at as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
                at += 1;
            }
            table
        };
        let before: u64 = TABLE.iter().fold(0, |sum, value| sum ^ value);
        let forgotten = forget_code();
        if cfg!(target_os = "linux") {
            assert!(forgotten > 0, "the pages of this test program");
        } else {
            assert_eq!(forgotten, 0);
        }
        let after: u64 = TABLE.iter().fold(0, |sum, value| sum ^ value);
        assert_eq!(before, after);
        // And again, the threads at work.
        let threads: Vec<_> =
            (0..4).map(|_| std::thread::spawn(|| TABLE.iter().fold(0, |sum, value| sum ^ value))).collect();
        let _ = forget_code();
        for thread in threads {
            assert_eq!(thread.join().expect("read"), before);
        }
    }
}
