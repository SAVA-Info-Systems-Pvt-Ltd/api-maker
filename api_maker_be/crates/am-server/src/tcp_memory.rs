//! The memory the kernel of Linux gives all its TCP connections together (`net.ipv4.tcp_mem`), kept large enough for
//! the connections this server holds.
//!
//! The kernel counts that memory in pages, with three numbers : below the first it holds nothing back, above the
//! second (the pressure) it saves memory on every connection, and the third is the most : past it a connection
//! waits for memory, every connection of the machine, the ones to the databases and to Redis among them. As Linux
//! sets them up they are about 4.7 %, 6.2 % and 9.4 % of the memory of the machine.
//!
//! A connection which holds a short message nobody read yet holds a page of it, and so does one whose client did
//! not acknowledge yet what it was told. A server with a few thousand connections never comes near those numbers.
//! One which holds hundreds of thousands of clients of web socket events does, whenever they all do something
//! within the same second : they come back after a restart, they leave when a load balancer goes, they are all
//! told one event. 316,000 clients which left together filled the 728 MB an 8 GB machine gives its connections, and
//! while they did, nothing was said to Redis in time.
//!
//! So the server looks at its open connections once a second ([`keep`]), and keeps the pressure of the kernel above
//! two pages for each of them ([`PAGES_OF_A_CONNECTION`]), a quarter ahead of what it needs, the other two numbers
//! with it in the proportions Linux gives them ([`wanted`]). What makes it safe :
//!
//! - a number is only ever raised, each of the three by itself : what the kernel had, or what somebody set by hand,
//!   stays when it is more ;
//! - nothing is asked while the kernel has room already : a server with fewer than some tens of thousands of
//!   connections never writes anything ;
//! - never more than a share of the memory of the machine (`tcpMemoryPercent` of the settings, a quarter when they
//!   do not say) : the numbers are a limit, the kernel takes the memory only while a connection holds it, and gives
//!   it back ;
//! - `tcpMemoryPercent` 0 leaves the kernel as it is ;
//! - a server which may not write the numbers (it is not root, or runs in a container) says so once, with the line
//!   to run by hand, and goes on.
//!
//! The numbers are those of the machine, and stay after the server stops : the clients of a server which was
//! restarted find the room the server before it made.

use std::io;
use std::sync::Arc;
use std::time::Duration;

use crate::AppState;

/// The pages a connection is counted as : one for what its client sent and nobody read yet, one for what it is told
/// and did not acknowledge yet.
pub const PAGES_OF_A_CONNECTION: u64 = 2;
/// The most of the memory of the machine the settings can give the connections, in percent.
pub const MOST_PERCENT: u64 = 50;
/// How often the open connections are looked at.
const LOOKED_EVERY: Duration = Duration::from_secs(1);
/// Where Linux keeps the three numbers.
const TCP_MEM: &str = "/proc/sys/net/ipv4/tcp_mem";

/// The three numbers of `net.ipv4.tcp_mem`, in pages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pages {
    /// Below it, the kernel holds nothing back.
    pub low: u64,
    /// Above it, the kernel saves memory on every connection.
    pub pressure: u64,
    /// The most : past it, connections wait for memory.
    pub most: u64,
}

impl Pages {
    /// The numbers as the kernel writes them : three numbers, with blanks between them. `None` for anything else.
    #[must_use]
    pub fn read(text: &str) -> Option<Self> {
        let mut numbers = text.split_whitespace().map(str::parse::<u64>);
        let (Some(Ok(low)), Some(Ok(pressure)), Some(Ok(most)), None) =
            (numbers.next(), numbers.next(), numbers.next(), numbers.next())
        else {
            return None;
        };
        Some(Self { low, pressure, most })
    }

    /// The numbers as the kernel reads them (`sysctl -w net.ipv4.tcp_mem="…"`).
    #[must_use]
    pub fn written(&self) -> String {
        format!("{} {} {}", self.low, self.pressure, self.most)
    }
}

/// The numbers the kernel should have for `connections` open connections when it has `now`, on a machine of
/// `memory` pages whose connections may take `percent` % of it. `None` when it has room already, when nothing more
/// may be asked for, or when the settings say to leave it (`percent` 0).
///
/// The pressure is two pages for each connection and a quarter more, so that the next clients do not make it be
/// written again at once ; the two other numbers follow it as Linux sets them (three quarters of it, and one and a
/// half times it). No number is ever lowered.
#[must_use]
pub fn wanted(now: Pages, connections: u64, memory: u64, percent: u64) -> Option<Pages> {
    if percent == 0 || memory == 0 {
        return None;
    }
    let needed = connections.saturating_mul(PAGES_OF_A_CONNECTION);
    if needed <= now.pressure {
        return None;
    }
    // The most the settings allow, and the pressure which goes with it.
    let most = u64::try_from(u128::from(memory) * u128::from(percent.min(MOST_PERCENT)) / 100).unwrap_or(u64::MAX);
    let pressure = (needed.saturating_add(needed / 4)).min(most / 3 * 2);
    if pressure <= now.pressure {
        return None;
    }
    Some(Pages {
        low: (pressure / 4 * 3).max(now.low),
        pressure,
        most: (pressure.saturating_add(pressure / 2)).max(now.most),
    })
}

/// Where the numbers are read and written : the kernel, or what stands for it in a test.
pub trait Kernel {
    /// The numbers the kernel has. `None` where there are none (no Linux), or they can not be read.
    fn numbers(&self) -> Option<Pages>;
    /// The memory of the machine, in pages.
    fn memory(&self) -> Option<u64>;
    /// Gives the kernel new numbers.
    ///
    /// # Errors
    ///
    /// When the process may not (it is not root, it runs in a container).
    fn give(&self, pages: Pages) -> io::Result<()>;
}

/// The kernel of the machine.
#[derive(Debug, Clone, Copy, Default)]
pub struct Linux;

impl Kernel for Linux {
    fn numbers(&self) -> Option<Pages> {
        Pages::read(&std::fs::read_to_string(TCP_MEM).ok()?)
    }

    fn memory(&self) -> Option<u64> {
        #[cfg(unix)]
        {
            let page = rustix::param::page_size() as u64;
            crate::server::memory_of_the_machine().map(|bytes| bytes / page.max(1))
        }
        #[cfg(not(unix))]
        {
            None
        }
    }

    fn give(&self, pages: Pages) -> io::Result<()> {
        std::fs::write(TCP_MEM, pages.written())
    }
}

/// What a look at the connections did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Looked {
    /// The kernel has room, or is left as it is.
    Enough,
    /// The kernel was given more.
    Raised {
        /// What it had.
        from: Pages,
        /// What it has now.
        to: Pages,
    },
    /// The kernel did not take the numbers : said once, then not asked again.
    Refused {
        /// What it should have.
        wanted: Pages,
        /// Why not.
        why: String,
    },
}

/// Keeps the numbers of a kernel above what the connections of a server need.
#[derive(Debug)]
pub struct Keeper<K> {
    kernel: K,
    percent: u64,
    /// The kernel did not take the numbers once : it is not asked again.
    refused: bool,
}

impl<K: Kernel> Keeper<K> {
    /// A keeper which lets the connections take `percent` % of the memory of the machine at most.
    pub const fn new(kernel: K, percent: u64) -> Self {
        Self { kernel, percent, refused: false }
    }

    /// Whether there is anything to keep : the settings ask for it, and the kernel has such numbers.
    pub fn is_of_use(&self) -> bool {
        self.percent > 0 && self.kernel.numbers().is_some() && self.kernel.memory().is_some()
    }

    /// The kernel is given what `connections` open connections need, when it has less.
    pub fn look(&mut self, connections: u64) -> Looked {
        if self.refused || self.percent == 0 {
            return Looked::Enough;
        }
        let (Some(from), Some(memory)) = (self.kernel.numbers(), self.kernel.memory()) else { return Looked::Enough };
        let Some(to) = wanted(from, connections, memory, self.percent) else { return Looked::Enough };
        match self.kernel.give(to) {
            Ok(()) => Looked::Raised { from, to },
            Err(error) => {
                self.refused = true;
                Looked::Refused { wanted: to, why: error.to_string() }
            }
        }
    }
}

/// A number of pages as megabytes, for a sentence.
fn megabytes(pages: u64, page: u64) -> u64 {
    pages.saturating_mul(page) / (1024 * 1024)
}

/// What a look says in the log, when it says anything : the sentence, and whether it is a warning.
#[must_use]
pub fn said(looked: &Looked, connections: u64, page: u64) -> Option<(bool, String)> {
    match looked {
        Looked::Enough => None,
        Looked::Raised { from, to } => Some((
            false,
            format!(
                "the kernel gives the TCP connections of this machine up to {} MB together, {} MB before \
                 (net.ipv4.tcp_mem = {}) : room for the {connections} connections which are open",
                megabytes(to.most, page),
                megabytes(from.most, page),
                to.written(),
            ),
        )),
        Looked::Refused { wanted, why } => Some((
            true,
            format!(
                "The memory the kernel gives the TCP connections of this machine could not be raised for the \
                 {connections} connections which are open ({why}) : when they all send or are told something at the \
                 same moment, every connection of the machine waits for memory. By hand, as root : sysctl -w \
                 net.ipv4.tcp_mem=\"{}\"",
                wanted.written(),
            ),
        )),
    }
}

/// What a server says of the numbers when it starts : what the kernel gives its connections now, and how far the
/// server may raise it. `None` where there are no such numbers.
#[must_use]
pub fn said_at_the_start(kernel: &impl Kernel, percent: u64) -> Option<String> {
    let (numbers, memory) = (kernel.numbers()?, kernel.memory()?);
    let share = |pages: u64| pages.saturating_mul(100) / memory.max(1);
    Some(if percent == 0 {
        format!(
            "the kernel gives the TCP connections of this machine up to {} % of its memory together \
             (net.ipv4.tcp_mem = {}) : left as it is (tcpMemoryPercent 0)",
            share(numbers.most),
            numbers.written(),
        )
    } else {
        format!(
            "the kernel gives the TCP connections of this machine up to {} % of its memory together \
             (net.ipv4.tcp_mem = {}) : raised as the connections of this server come, two pages for each, up to {} %",
            share(numbers.most),
            numbers.written(),
            percent.min(MOST_PERCENT),
        )
    })
}

/// Looks at the open connections of a server once a second, for as long as it runs, and keeps the numbers of the
/// kernel above what they need. Ends at once where there is nothing to keep (the settings say 0, or no Linux).
pub async fn keep(state: Arc<AppState>) {
    let mut keeper = Keeper::new(Linux, state.settings.am.tcp_memory_percent);
    if !keeper.is_of_use() {
        return;
    }
    #[cfg(unix)]
    let page = rustix::param::page_size() as u64;
    #[cfg(not(unix))]
    let page = 4096;
    let mut tick = tokio::time::interval(LOOKED_EVERY);
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        tick.tick().await;
        // Every connection which is open, the ones which are still being read among them : the web sockets alone
        // where the connections are not counted.
        let connections = state.intake.open_connections().unwrap_or_else(|| state.ws.count()) as u64;
        match said(&keeper.look(connections), connections, page) {
            Some((true, sentence)) => tracing::warn!("⚠️ {sentence}"),
            Some((false, sentence)) => tracing::info!("{sentence}"),
            None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};

    use super::*;

    /// The numbers Linux gives a machine of 8 GB (2,032,896 pages of 4 KiB), and its memory.
    const OF_8_GB: Pages = Pages { low: 93_126, pressure: 124_168, most: 186_252 };
    const PAGES_OF_8_GB: u64 = 2_032_896;

    /// A kernel which keeps its numbers in the test, takes them or refuses them, and counts how often it was asked.
    struct Stood {
        numbers: Cell<Option<Pages>>,
        memory: Option<u64>,
        refuses: bool,
        given: RefCell<Vec<Pages>>,
    }

    impl Stood {
        fn with(numbers: Pages) -> Self {
            Self {
                numbers: Cell::new(Some(numbers)),
                memory: Some(PAGES_OF_8_GB),
                refuses: false,
                given: RefCell::default(),
            }
        }
    }

    impl Kernel for &Stood {
        fn numbers(&self) -> Option<Pages> {
            self.numbers.get()
        }

        fn memory(&self) -> Option<u64> {
            self.memory
        }

        fn give(&self, pages: Pages) -> io::Result<()> {
            self.given.borrow_mut().push(pages);
            if self.refuses {
                return Err(io::Error::new(io::ErrorKind::PermissionDenied, "Permission denied"));
            }
            self.numbers.set(Some(pages));
            Ok(())
        }
    }

    #[test]
    fn the_numbers_of_the_kernel_are_three_numbers() {
        assert_eq!(Pages::read("93126\t124168\t186252\n"), Some(OF_8_GB));
        assert_eq!(Pages::read("  1 2   3 "), Some(Pages { low: 1, pressure: 2, most: 3 }));
        for text in ["", "1 2", "1 2 3 4", "a b c", "1 2 -3", "1.5 2 3"] {
            assert_eq!(Pages::read(text), None, "{text:?}");
        }
        assert_eq!(OF_8_GB.written(), "93126 124168 186252");
        assert_eq!(Pages::read(&OF_8_GB.written()), Some(OF_8_GB));
    }

    #[test]
    fn a_server_with_few_connections_leaves_the_kernel_as_it_is() {
        // Two pages for each connection fit under the pressure the kernel has : up to 62,084 connections on 8 GB.
        for connections in [0, 1, 1_000, 10_000, 62_084] {
            assert_eq!(wanted(OF_8_GB, connections, PAGES_OF_8_GB, 25), None, "{connections} connections");
        }
        assert!(wanted(OF_8_GB, 62_085, PAGES_OF_8_GB, 25).is_some());
    }

    #[test]
    fn the_kernel_is_given_two_pages_for_each_connection_and_a_quarter_more() {
        // 100,000 connections : 200,000 pages, a quarter ahead ; the two other numbers as Linux sets them.
        assert_eq!(
            wanted(OF_8_GB, 100_000, PAGES_OF_8_GB, 25),
            Some(Pages { low: 187_500, pressure: 250_000, most: 375_000 })
        );
        // The numbers are in their order, and none is less than the kernel had.
        for connections in (62_085..1_200_000).step_by(7_919) {
            let pages = wanted(OF_8_GB, connections, PAGES_OF_8_GB, 25).expect("more than the kernel has");
            assert!(pages.low <= pages.pressure && pages.pressure <= pages.most, "{connections} : {pages:?}");
            assert!(pages.low >= OF_8_GB.low && pages.pressure > OF_8_GB.pressure && pages.most >= OF_8_GB.most);
        }
    }

    #[test]
    fn the_connections_never_get_more_than_their_share_of_the_memory() {
        // A quarter of 8 GB is 508,224 pages : the most, with its pressure at two thirds of it.
        let full = Pages { low: 254_112, pressure: 338_816, most: 508_224 };
        for connections in [136_000, 300_000, 1_000_000, u64::MAX / 2, u64::MAX] {
            assert_eq!(wanted(OF_8_GB, connections, PAGES_OF_8_GB, 25), Some(full), "{connections} connections");
        }
        // Once it is there, nothing more is asked : not for more clients, and not again and again.
        assert_eq!(wanted(full, 1_000_000, PAGES_OF_8_GB, 25), None);
        // Another share of the settings ; one past the most they can say is the most.
        assert_eq!(wanted(OF_8_GB, 1_000_000, PAGES_OF_8_GB, 10).map(|pages| pages.most), Some(203_289));
        assert_eq!(wanted(OF_8_GB, 1_000_000, PAGES_OF_8_GB, 50), wanted(OF_8_GB, 1_000_000, PAGES_OF_8_GB, 99));
        // A share which is less than the kernel gives by itself asks for nothing.
        assert_eq!(wanted(OF_8_GB, 1_000_000, PAGES_OF_8_GB, 5), None);
        // A machine of 1 GB (246,016 pages) : a quarter of it, however many connections its open files allow.
        let of_1_gb = Pages { low: 11_532, pressure: 15_376, most: 23_064 };
        assert_eq!(wanted(of_1_gb, 1_000_000, 246_016, 25).map(|pages| pages.most), Some(61_503));
        assert_eq!(wanted(of_1_gb, 5_000, 246_016, 25), None, "a small server is left alone");
    }

    #[test]
    fn no_number_is_ever_lowered() {
        // Somebody gave the kernel more by hand : it stays, whatever the connections are.
        let by_hand = Pages { low: 400_000, pressure: 500_000, most: 2_000_000 };
        for connections in [0, 100_000, 240_000] {
            assert_eq!(wanted(by_hand, connections, PAGES_OF_8_GB, 25), None, "{connections} connections");
        }
        // A most which is above the share, a pressure which is under what the connections need : the pressure goes
        // up to the share, the most stays where it was put.
        let odd = Pages { low: 300_000, pressure: 100_000, most: 900_000 };
        assert_eq!(
            wanted(odd, 100_000, PAGES_OF_8_GB, 25),
            Some(Pages { low: 300_000, pressure: 250_000, most: 900_000 })
        );
        // More connections never mean less, and fewer connections change nothing.
        let mut had = OF_8_GB;
        for connections in [50_000, 80_000, 70_000, 200_000, 10, 350_000, 0, 349_000] {
            if let Some(more) = wanted(had, connections, PAGES_OF_8_GB, 25) {
                assert!(more.low >= had.low && more.pressure > had.pressure && more.most >= had.most);
                had = more;
            }
        }
        assert_eq!(had, Pages { low: 254_112, pressure: 338_816, most: 508_224 });
    }

    #[test]
    fn the_settings_can_leave_the_kernel_as_it_is() {
        assert_eq!(wanted(OF_8_GB, 1_000_000, PAGES_OF_8_GB, 0), None);
        assert_eq!(wanted(OF_8_GB, 1_000_000, 0, 25), None, "a machine whose memory is not known");
        let kernel = Stood::with(OF_8_GB);
        let mut keeper = Keeper::new(&kernel, 0);
        assert!(!keeper.is_of_use());
        assert_eq!(keeper.look(1_000_000), Looked::Enough);
        assert_eq!(*kernel.given.borrow(), []);
    }

    #[test]
    fn the_kernel_is_given_more_as_the_connections_come_and_keeps_it_when_they_go() {
        let kernel = Stood::with(OF_8_GB);
        let mut keeper = Keeper::new(&kernel, 25);
        assert!(keeper.is_of_use());
        // The clients of a server which was restarted come back within seconds : a look a second.
        assert_eq!(keeper.look(15_000), Looked::Enough);
        assert_eq!(keeper.look(60_000), Looked::Enough);
        let first = Pages { low: 140_625, pressure: 187_500, most: 281_250 };
        assert_eq!(keeper.look(75_000), Looked::Raised { from: OF_8_GB, to: first });
        // A quarter ahead : the next clients change nothing.
        assert_eq!(keeper.look(90_000), Looked::Enough);
        let second = Pages { low: 225_000, pressure: 300_000, most: 450_000 };
        assert_eq!(keeper.look(120_000), Looked::Raised { from: first, to: second });
        let full = Pages { low: 254_112, pressure: 338_816, most: 508_224 };
        assert_eq!(keeper.look(300_000), Looked::Raised { from: second, to: full });
        // They all leave : the kernel keeps what it has, for when they come back.
        for connections in [300_000, 20, 0, 300_000, 1_000_000] {
            assert_eq!(keeper.look(connections), Looked::Enough);
        }
        assert_eq!(kernel.numbers.get(), Some(full));
        assert_eq!(*kernel.given.borrow(), [first, second, full], "written three times, and never again");
    }

    #[test]
    fn a_kernel_which_does_not_take_the_numbers_is_asked_once() {
        let kernel = Stood { refuses: true, ..Stood::with(OF_8_GB) };
        let mut keeper = Keeper::new(&kernel, 25);
        let wanted = Pages { low: 187_500, pressure: 250_000, most: 375_000 };
        let looked = keeper.look(100_000);
        assert_eq!(looked, Looked::Refused { wanted, why: "Permission denied".to_owned() });
        let (warning, sentence) = said(&looked, 100_000, 4096).expect("said");
        assert!(warning);
        assert!(sentence.contains("sysctl -w net.ipv4.tcp_mem=\"187500 250000 375000\""), "{sentence}");
        assert!(sentence.contains("Permission denied") && sentence.contains("100000 connections"), "{sentence}");
        // Not again : neither for the same connections, nor for more.
        assert_eq!(keeper.look(100_000), Looked::Enough);
        assert_eq!(keeper.look(900_000), Looked::Enough);
        assert_eq!(kernel.given.borrow().len(), 1);
        assert_eq!(kernel.numbers.get(), Some(OF_8_GB), "the kernel is as it was");
    }

    #[test]
    fn a_machine_without_these_numbers_is_left_alone() {
        // No Linux, or a container which does not show them.
        let none = Stood { numbers: Cell::new(None), ..Stood::with(OF_8_GB) };
        let mut keeper = Keeper::new(&none, 25);
        assert!(!keeper.is_of_use());
        assert_eq!(keeper.look(1_000_000), Looked::Enough);
        let no_memory = Stood { memory: None, ..Stood::with(OF_8_GB) };
        let mut keeper = Keeper::new(&no_memory, 25);
        assert!(!keeper.is_of_use());
        assert_eq!(keeper.look(1_000_000), Looked::Enough);
        assert_eq!(*no_memory.given.borrow(), []);
    }

    #[test]
    fn a_server_says_at_its_start_what_the_kernel_has() {
        let kernel = Stood::with(OF_8_GB);
        assert_eq!(
            said_at_the_start(&&kernel, 25).as_deref(),
            Some(
                "the kernel gives the TCP connections of this machine up to 9 % of its memory together \
                 (net.ipv4.tcp_mem = 93126 124168 186252) : raised as the connections of this server come, two pages \
                 for each, up to 25 %"
            )
        );
        assert!(said_at_the_start(&&kernel, 0).expect("said").ends_with("left as it is (tcpMemoryPercent 0)"));
        let none = Stood { numbers: Cell::new(None), ..Stood::with(OF_8_GB) };
        assert_eq!(said_at_the_start(&&none, 25), None);
    }

    #[test]
    fn a_raise_is_said_with_what_the_kernel_has_now() {
        let to = Pages { low: 187_500, pressure: 250_000, most: 375_000 };
        let (warning, sentence) = said(&Looked::Raised { from: OF_8_GB, to }, 100_000, 4096).expect("said");
        assert!(!warning);
        assert_eq!(
            sentence,
            "the kernel gives the TCP connections of this machine up to 1464 MB together, 727 MB before \
             (net.ipv4.tcp_mem = 187500 250000 375000) : room for the 100000 connections which are open"
        );
        assert_eq!(said(&Looked::Enough, 5, 4096), None);
    }

    /// On Linux, as any user : the numbers of the machine are read, and a keeper which has nothing to raise writes
    /// nothing.
    #[test]
    fn the_numbers_of_this_machine_are_read_where_it_has_them() {
        let Some(numbers) = Linux.numbers() else { return };
        assert!(numbers.low <= numbers.pressure && numbers.pressure <= numbers.most, "{numbers:?}");
        let memory = Linux.memory().expect("the memory of a Linux machine");
        assert!(memory > numbers.most, "{numbers:?} of {memory} pages");
        let mut keeper = Keeper::new(Linux, 25);
        assert!(keeper.is_of_use());
        assert_eq!(keeper.look(0), Looked::Enough);
        assert_eq!(Linux.numbers(), Some(numbers));
    }
}
