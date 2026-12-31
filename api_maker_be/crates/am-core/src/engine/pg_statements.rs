//! The statements a connection to PostgreSQL keeps prepared, as PostgREST keeps them (`db-prepared-statements`) : a
//! statement sent again is bound to the one the server parsed before, instead of being parsed again. PostgreSQL keeps
//! its analysis, and after a few runs one plan for every value when that plan costs no more than the ones made for each
//! value (its plan cache). Midday's read of a person and of their team, with row level security on both tables, took
//! 0.685 ms to plan and 0.231 ms to run (17 Dec 2026).
//!
//! The server keeps a statement for the session, by its name. Each name is new (`am_<tag of the process>_<n>`) : a name
//! the cache forgot is never taken for another statement, not even by another engine behind the same pooler. A statement
//! counts as kept once the server said it parsed it (`ParseComplete`) : after an error the server skips the rest of the
//! exchange, the statements it would have parsed too. Past [`MOST`] statements or [`MOST_BYTES`] of SQL, the ones used
//! least lately are closed, before anything else of the next exchange, so that no error of that exchange skips a `Close`.
//!
//! What makes a kept statement wrong, and what is done about it :
//!
//! - what the database holds changes : PostgreSQL plans again by itself, but the types of the values and of the columns
//!   stay the ones of the first parse. The pool forgets every statement when the schema cache is read again (its
//!   generation, [`Statements::begin`]), as PostgREST empties its pool then ;
//! - the columns of a statement changed all the same (`0A000`, `cached plan must not change result type`), or the server
//!   no longer has it (`26000` : `DISCARD ALL`, `DEALLOCATE`, a pooler of transactions which hands the next transaction
//!   to another session) : the connection forgets its statements (every connection of the pool for the first), and a
//!   transaction which began in that exchange runs once more, its statements parsed again ([`Stale`]) ;
//! - a connection which is closed takes its statements with it : a new one has none.
//!
//! The statements of the generated APIs are sent alone, each in a transaction of its own ([`Statements::way_alone`]). Of these
//! only the ones are kept whose rows are found the same way whatever is asked for ([`am_sql::Built::has_one_plan`] : a page of a
//! table, the row of a key), so a plan for every value is the plan each value would get. One is kept once its connection sent it
//! [`OFTEN`] times, for [`LIVES`] at the most : what changed in the database behind the back of API Maker (the type of a column,
//! how large a table is) is wrong for a minute, not for as long as the connection lives. The server is not asked for the columns
//! of a kept one again : it refuses it when these changed. Measured on 31 Dec 2026 on a server of $5 a month : a page of ten
//! rows took PostgreSQL 70 µs of its processor in the place of 128, a row by its key 117 in the place of 193.

use std::hash::BuildHasher as _;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock};

use super::postgres::Columns;

/// The most statements one connection keeps prepared. The server keeps each with its parse tree and its plans, in the
/// memory of the connection's process : PostgREST keeps every one, sqlx 100, pgjdbc 256.
pub(super) const MOST: usize = 128;

/// The most SQL one connection keeps prepared, in bytes : the server keeps much more for each statement (its parse tree,
/// its plans). A statement unlike the few an app sends (thousands of conditions in `or`), each one new, would otherwise
/// stay there. One longer than a sixteenth of it is never kept.
pub(super) const MOST_BYTES: usize = 1 << 20;

/// How many times a connection sends a statement of a generated API before it keeps it, and for how many seconds it does then.
pub(super) const OFTEN: u8 = 3;
pub(super) const LIVES: u64 = 60;

/// What the names of the statements of this process begin with : two engines behind one pooler never give the same name.
static TAG: LazyLock<String> = LazyLock::new(|| format!("am_{}_", &uuid::Uuid::new_v4().simple().to_string()[..8]));

/// The number of the last name given.
static NAMED: AtomicU64 = AtomicU64::new(0);

/// A name no statement of this process had.
fn new_name() -> String {
    format!("{}{}", *TAG, NAMED.fetch_add(1, Ordering::Relaxed) + 1)
}

/// How a statement of an exchange is sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Way {
    /// Parsed as the unnamed statement : the server parses and plans it again, and forgets it at the next one.
    Unnamed,
    /// Parsed under this name, which the server keeps, then run.
    Prepare(String),
    /// Run as the statement of this name, which the server kept.
    Bind(String),
}

impl Way {
    /// The name of the statement the values are bound to : `""` for the unnamed one.
    pub(super) fn name(&self) -> &str {
        match self {
            Self::Unnamed => "",
            Self::Prepare(name) | Self::Bind(name) => name,
        }
    }

    /// Whether the statement is parsed in the exchange.
    pub(super) const fn parses(&self) -> bool {
        !matches!(self, Self::Bind(_))
    }
}

/// What a refusal of the server says of the statements a connection kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Stale {
    /// The connection's statements are not the server's : it no longer has one (`26000`), or it has a name the
    /// connection never gave it (`42P05`).
    Connection,
    /// The columns of a kept statement changed (`0A000`) : what the database holds changed, for every connection.
    Pool,
}

impl Stale {
    /// What the refusal `code` of a statement sent `way` says, when the server refused it before it bound it
    /// (`before_bound` : at its parse or at its bind, not while it ran).
    pub(super) fn of(way: &Way, before_bound: bool, code: &str) -> Option<Self> {
        if !before_bound {
            return None;
        }
        match (way, code) {
            (Way::Bind(_), "26000") | (Way::Prepare(_), "42P05") => Some(Self::Connection),
            (Way::Bind(_), "0A000") => Some(Self::Pool),
            _ => None,
        }
    }
}

/// A statement kept.
#[derive(Debug)]
struct Kept {
    /// Its name on the server.
    name: String,
    /// When it was last sent : a tick of [`Statements::clock`].
    used: u64,
    /// The server said it parsed it.
    made: bool,
    /// When it was given its name, in seconds of the process.
    since: u64,
    /// The columns of its rows, once the server said them.
    columns: Option<Arc<Columns>>,
}

/// The statements sent alone lately which are not kept, each by the print of its text, with how many times it was sent. Each has
/// four places to be at. A new one takes the place of the one there which was sent least (of the first of them : the others
/// come further, however many statements are sent in turn).
#[derive(Debug, Default)]
struct Lately([[(u64, u8); 4]; 8]);

impl Lately {
    #[expect(clippy::cast_possible_truncation, reason = "one of eight")]
    fn places(&mut self, print: u64) -> &mut [(u64, u8); 4] {
        &mut self.0[print as usize % 8]
    }

    /// It is sent once more. Gives how many times it was.
    fn sent(&mut self, print: u64) -> u8 {
        let places = self.places(print);
        if let Some((_, times)) = places.iter_mut().find(|place| place.0 == print) {
            *times = times.saturating_add(1);
            return *times;
        }
        if let Some(least) = places.iter_mut().min_by_key(|place| place.1) {
            *least = (print, 1);
        }
        1
    }

    fn forgets(&mut self, print: u64) {
        for place in self.places(print).iter_mut().filter(|place| place.0 == print) {
            *place = (0, 0);
        }
    }
}

/// The statements one connection keeps prepared, by their SQL.
#[derive(Debug)]
pub(super) struct Statements {
    kept: crate::FastMap<String, Kept>,
    /// The ones sent alone which are not kept yet.
    lately: Lately,
    /// The most it keeps.
    most: usize,
    /// The most SQL it keeps, in bytes.
    most_bytes: usize,
    /// The SQL it keeps, in bytes.
    bytes: usize,
    /// Counts the statements sent : the smaller the tick of a statement, the longer it was not sent.
    clock: u64,
    /// The generation of the pool the statements were prepared in.
    generation: u64,
    /// The names to close before the next statements are sent.
    closing: Vec<String>,
}

impl Default for Statements {
    fn default() -> Self {
        Self::keeping(MOST, MOST_BYTES)
    }
}

impl Statements {
    /// No statement yet, at most `most` kept, of `most_bytes` of SQL in all.
    pub(super) fn keeping(most: usize, most_bytes: usize) -> Self {
        let (kept, lately) = (crate::FastMap::default(), Lately::default());
        Self { kept, lately, most, most_bytes, bytes: 0, clock: 0, generation: 0, closing: Vec::new() }
    }

    /// Starts an exchange on a pool whose statements are at `generation` : what was kept is forgotten when the pool forgot
    /// its statements since. Gives the tick the exchange starts at.
    pub(super) fn begin(&mut self, generation: u64) -> u64 {
        if generation != self.generation {
            self.forget();
            self.generation = generation;
        }
        self.clock += 1;
        self.clock
    }

    /// How `sql` is sent in the exchange which started at `start` : bound to the statement kept for it, else parsed under a
    /// new name (the ones used least lately closed when there is no room), else parsed unnamed : a statement too long to
    /// be kept, or one there is no room for when every statement kept is one of this exchange.
    pub(super) fn way(&mut self, sql: &str, start: u64) -> Way {
        self.clock += 1;
        if let Some(kept) = self.kept.get_mut(sql) {
            // One parsed earlier in this exchange is there by the time the server binds it : the server stops at the
            // first error.
            if kept.made || kept.used > start {
                kept.used = self.clock;
                return Way::Bind(kept.name.clone());
            }
            self.remove(sql);
        }
        if sql.len() > self.most_bytes / 16 {
            return Way::Unnamed;
        }
        while self.kept.len() >= self.most || self.bytes + sql.len() > self.most_bytes {
            if !self.close_oldest(start) {
                return Way::Unnamed;
            }
        }
        let name = new_name();
        self.bytes += sql.len();
        let since = super::seconds_of_the_process();
        let kept = Kept { name: name.clone(), used: self.clock, made: false, since, columns: None };
        self.kept.insert(sql.to_owned(), kept);
        Way::Prepare(name)
    }

    /// How a statement is sent alone whose rows are found the same way whatever its values are : as [`Self::way`] says, once it
    /// was sent often, and parsed again after a while ([`LIVES`]). `generation` : see [`Self::begin`].
    pub(super) fn way_alone(&mut self, sql: &str, generation: u64) -> Way {
        let start = self.begin(generation);
        match self.kept.get(sql) {
            Some(kept) if super::seconds_of_the_process().saturating_sub(kept.since) < LIVES => {}
            Some(_) => self.close(sql),
            None => {
                let print = self.kept.hasher().hash_one(sql);
                if self.lately.sent(print) < OFTEN {
                    return Way::Unnamed;
                }
                self.lately.forgets(print);
            }
        }
        self.way(sql, start)
    }

    /// The columns of the rows of a statement which is kept, when the server said them.
    pub(super) fn columns(&self, sql: &str) -> Option<Arc<Columns>> {
        self.kept.get(sql).and_then(|kept| kept.columns.clone())
    }

    /// The server said the columns of the rows of a statement which is kept.
    pub(super) fn has_columns(&mut self, sql: &str, columns: &Arc<Columns>) {
        if let Some(kept) = self.kept.get_mut(sql) {
            kept.columns = Some(Arc::clone(columns));
        }
    }

    /// Forgets a statement, as if it was never sent. The server is told with the next one which is kept.
    pub(super) fn close(&mut self, sql: &str) {
        if let Some(kept) = self.remove(sql)
            && kept.made
        {
            self.closing.push(kept.name);
        }
    }

    /// Forgets the statement kept for `sql`.
    fn remove(&mut self, sql: &str) -> Option<Kept> {
        let kept = self.kept.remove(sql)?;
        self.bytes -= sql.len();
        Some(kept)
    }

    /// Closes the statement used least lately, unless it is one of the exchange which started at `start` : whether there is
    /// room now.
    fn close_oldest(&mut self, start: u64) -> bool {
        let oldest = self
            .kept
            .iter()
            .filter(|(_, kept)| kept.used < start)
            .min_by_key(|(_, kept)| kept.used)
            .map(|(sql, _)| sql.clone());
        let Some(sql) = oldest else { return false };
        if let Some(kept) = self.remove(&sql)
            && kept.made
        {
            self.closing.push(kept.name);
        }
        true
    }

    /// The names to close, taken : they are sent before the statements of the exchange.
    pub(super) fn take_closing(&mut self) -> Vec<String> {
        std::mem::take(&mut self.closing)
    }

    /// Ends an exchange : of the statements it asked the server to parse (`ways`, one for each of `sqls`), the server
    /// parsed the first `parsed`. The ones after were never made : they are forgotten.
    pub(super) fn settle<'a>(&mut self, sqls: impl Iterator<Item = &'a str>, ways: &[Way], parsed: usize) {
        let mut parses = 0;
        for (sql, way) in sqls.zip(ways) {
            if !way.parses() {
                continue;
            }
            let made = parses < parsed;
            parses += 1;
            let Way::Prepare(name) = way else { continue };
            if !self.kept.get(sql).is_some_and(|kept| kept.name == *name) {
                continue;
            }
            if made {
                if let Some(kept) = self.kept.get_mut(sql) {
                    kept.made = true;
                }
            } else {
                self.remove(sql);
            }
        }
    }

    /// Forgets every statement : the ones the server made are closed before the next statements.
    pub(super) fn forget(&mut self) {
        self.bytes = 0;
        for (_, kept) in self.kept.drain() {
            if kept.made {
                self.closing.push(kept.name);
            }
        }
    }

    /// How many statements are kept.
    #[cfg(test)]
    pub(super) fn len(&self) -> usize {
        self.kept.len()
    }

    /// The SQL kept, in bytes.
    #[cfg(test)]
    fn bytes(&self) -> usize {
        debug_assert_eq!(self.bytes, self.kept.keys().map(String::len).sum::<usize>());
        self.bytes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The server parses every statement it is asked to.
    const ALL: usize = usize::MAX;

    /// One exchange of these statements : how each is sent, the server having parsed the first `parsed` of those it was
    /// asked to parse.
    fn exchange(statements: &mut Statements, generation: u64, sqls: &[&str], parsed: usize) -> Vec<Way> {
        let start = statements.begin(generation);
        let ways: Vec<Way> = sqls.iter().map(|sql| statements.way(sql, start)).collect();
        statements.settle(sqls.iter().copied(), &ways, parsed);
        ways
    }

    fn names(ways: &[Way]) -> Vec<String> {
        ways.iter().map(|way| way.name().to_owned()).collect()
    }

    /// A statement sent alone, which the server parses : how it is sent.
    fn alone(statements: &mut Statements, sql: &str) -> Way {
        let way = statements.way_alone(sql, 0);
        statements.settle(std::iter::once(sql), std::slice::from_ref(&way), 1);
        way
    }

    #[test]
    fn a_statement_sent_alone_is_kept_once_it_is_sent_often() {
        let mut statements = Statements::default();
        for _ in 1..OFTEN {
            assert_eq!(alone(&mut statements, "a"), Way::Unnamed);
        }
        let Way::Prepare(name) = alone(&mut statements, "a") else { panic!("it is kept now") };
        assert_eq!(alone(&mut statements, "a"), Way::Bind(name.clone()));
        assert!(statements.columns("a").is_none(), "the server did not say them");
        statements.has_columns("a", &Arc::default());
        assert!(statements.columns("a").is_some() && statements.columns("b").is_none());
        // The minute is over : the server parses it again, and closes the old one before.
        super::super::tests_let_pass(LIVES - 1);
        assert_eq!(alone(&mut statements, "a"), Way::Bind(name.clone()));
        super::super::tests_let_pass(1);
        assert!(matches!(alone(&mut statements, "a"), Way::Prepare(new) if new != name));
        assert_eq!(statements.take_closing(), [name]);
        assert!(statements.columns("a").is_none(), "they are asked for again");
        // The server refused it : it counts as one which was never sent.
        statements.close("a");
        assert_eq!((statements.len(), statements.take_closing().len()), (0, 1));
        for _ in 1..OFTEN {
            assert_eq!(alone(&mut statements, "a"), Way::Unnamed);
        }
        assert!(matches!(alone(&mut statements, "a"), Way::Prepare(_)));
        // One which can not be parsed is not kept, and one which is too long never is.
        for _ in 1..OFTEN {
            alone(&mut statements, "wrong");
        }
        let way = statements.way_alone("wrong", 0);
        statements.settle(std::iter::once("wrong"), &[way], 0);
        assert_eq!((statements.len(), statements.take_closing().len()), (1, 0));
        let long = "x".repeat(MOST_BYTES / 16 + 1);
        for _ in 0..=OFTEN {
            assert_eq!(alone(&mut statements, &long), Way::Unnamed);
        }
    }

    /// However many are sent in turn, none holds up the others for ever.
    #[test]
    fn every_statement_sent_often_is_kept_in_the_end() {
        for many in [2, 5, 40, 100] {
            let mut statements = Statements::default();
            let all: Vec<String> = (0..many).map(|n| format!("SELECT {n}")).collect();
            for _ in 0..100 {
                for sql in &all {
                    alone(&mut statements, sql);
                }
            }
            assert_eq!(statements.len(), many);
        }
    }

    #[test]
    fn a_statement_sent_again_is_bound_to_the_one_the_server_kept() {
        let mut statements = Statements::default();
        let sent = ["BEGIN READ ONLY", "SELECT note FROM notes WHERE id = $1", "COMMIT"];
        let first = exchange(&mut statements, 0, &sent, ALL);
        assert!(first.iter().all(|way| matches!(way, Way::Prepare(_))), "{first:?}");
        for _ in 0..3 {
            let again = exchange(&mut statements, 0, &sent, ALL);
            assert!(again.iter().all(|way| matches!(way, Way::Bind(_))), "{again:?}");
            assert_eq!(names(&again), names(&first));
        }
        assert_eq!(statements.len(), 3);
        assert!(statements.take_closing().is_empty());
    }

    #[test]
    fn a_name_is_never_given_twice() {
        let mut one = Statements::keeping(1, MOST_BYTES);
        let mut other = Statements::default();
        let mut given = std::collections::HashSet::new();
        for round in 0..50 {
            let sql = format!("SELECT {round}");
            for statements in [&mut one, &mut other] {
                let ways = exchange(statements, 0, &[sql.as_str()], ALL);
                assert!(given.insert(ways[0].name().to_owned()), "{ways:?}");
            }
            // Forgotten and parsed again : under a new name.
            other.forget();
        }
        assert!(given.iter().all(|name| name.starts_with("am_") && name.len() < 64), "{given:?}");
    }

    #[test]
    fn the_statement_used_least_lately_is_closed_when_there_is_no_room() {
        let mut statements = Statements::keeping(2, MOST_BYTES);
        let a = names(&exchange(&mut statements, 0, &["a"], ALL));
        let b = names(&exchange(&mut statements, 0, &["b"], ALL));
        assert_eq!(names(&exchange(&mut statements, 0, &["a"], ALL)), a, "a sent again : b is the oldest");
        let c = exchange(&mut statements, 0, &["c"], ALL);
        assert!(matches!(c[0], Way::Prepare(_)));
        assert_eq!(statements.take_closing(), b);
        assert_eq!(exchange(&mut statements, 0, &["a"], ALL), [Way::Bind(a[0].clone())]);
        let b_again = exchange(&mut statements, 0, &["b"], ALL);
        assert!(matches!(&b_again[0], Way::Prepare(name) if *name != b[0]), "{b_again:?}");
        assert_eq!(statements.take_closing(), names(&c), "c was the oldest then");
        assert_eq!(statements.len(), 2);
    }

    #[test]
    fn the_sql_a_connection_keeps_is_bounded_too() {
        // 64 bytes at most : a statement of more than 4 is never kept.
        let mut statements = Statements::keeping(MOST, 64);
        assert_eq!(exchange(&mut statements, 0, &["SELECT"], ALL), [Way::Unnamed]);
        let first = exchange(&mut statements, 0, &["00"], ALL);
        for round in 1..32 {
            assert!(matches!(exchange(&mut statements, 0, &[format!("{round:02}").as_str()], ALL)[0], Way::Prepare(_)));
        }
        assert_eq!((statements.len(), statements.bytes()), (32, 64));
        assert!(statements.take_closing().is_empty());
        assert!(matches!(exchange(&mut statements, 0, &["zz"], ALL)[0], Way::Prepare(_)));
        assert_eq!(statements.take_closing(), names(&first), "the oldest made room");
        assert_eq!((statements.len(), statements.bytes()), (32, 64));
        // One of 4 bytes takes the place of two.
        assert!(matches!(exchange(&mut statements, 0, &["four"], ALL)[0], Way::Prepare(_)));
        assert_eq!(statements.take_closing().len(), 2);
        assert_eq!((statements.len(), statements.bytes()), (31, 64));
        statements.forget();
        assert_eq!((statements.len(), statements.bytes()), (0, 0));
    }

    #[test]
    fn no_statement_of_an_exchange_is_closed_for_another_of_it() {
        let mut statements = Statements::keeping(2, MOST_BYTES);
        let ways = exchange(&mut statements, 0, &["a", "b", "c"], ALL);
        assert!(matches!((&ways[0], &ways[1]), (Way::Prepare(_), Way::Prepare(_))), "{ways:?}");
        assert_eq!(ways[2], Way::Unnamed);
        assert!(statements.take_closing().is_empty());
        // The next exchange makes room among them.
        let next = exchange(&mut statements, 0, &["c"], ALL);
        assert!(matches!(next[0], Way::Prepare(_)));
        assert_eq!(statements.take_closing(), [ways[0].name().to_owned()]);
    }

    #[test]
    fn the_same_statement_twice_in_an_exchange_is_parsed_once() {
        let mut statements = Statements::default();
        let ways = exchange(&mut statements, 0, &["SELECT 1", "SELECT 1"], ALL);
        assert!(matches!(&ways[0], Way::Prepare(name) if ways[1] == Way::Bind(name.clone())), "{ways:?}");
        assert_eq!(statements.len(), 1);
    }

    #[test]
    fn what_the_server_did_not_parse_is_parsed_again_the_next_time() {
        let mut statements = Statements::default();
        // The server refused the second statement : it parsed the first, never the third.
        let first = exchange(&mut statements, 0, &["a", "b", "c"], 1);
        assert_eq!(statements.len(), 1);
        let next = exchange(&mut statements, 0, &["a", "b", "c"], ALL);
        assert_eq!(next[0], Way::Bind(first[0].name().to_owned()));
        for at in [1, 2] {
            assert!(matches!(&next[at], Way::Prepare(name) if *name != first[at].name()), "{next:?}");
        }
        assert!(statements.take_closing().is_empty(), "nothing the server never made is closed");
        // Sent twice in an exchange the server refused before it : not kept, made again under a new name.
        let refused = exchange(&mut statements, 0, &["d", "d"], 0);
        assert!(matches!(&refused[0], Way::Prepare(name) if refused[1] == Way::Bind(name.clone())), "{refused:?}");
        let later = exchange(&mut statements, 0, &["d"], ALL);
        assert!(matches!(&later[0], Way::Prepare(name) if *name != refused[0].name()), "{later:?}");
    }

    #[test]
    fn the_unnamed_statements_count_among_the_parses_of_the_server() {
        let mut statements = Statements::keeping(2, MOST_BYTES);
        exchange(&mut statements, 0, &["a", "b"], ALL);
        // c takes the place of a, the new a the place of b ; b and d have no room left and go unnamed. The server
        // parsed c, a and b, not d.
        let ways = exchange(&mut statements, 0, &["c", "a", "b", "d"], 3);
        assert!(matches!((&ways[0], &ways[1]), (Way::Prepare(_), Way::Prepare(_))), "{ways:?}");
        assert_eq!((&ways[2], &ways[3]), (&Way::Unnamed, &Way::Unnamed));
        assert_eq!(statements.take_closing().len(), 2);
        let next = exchange(&mut statements, 0, &["c", "a"], ALL);
        assert_eq!(next, [Way::Bind(ways[0].name().to_owned()), Way::Bind(ways[1].name().to_owned())]);
        // An unnamed statement parsed first, then the server refused it : the named one after it was never made.
        let mut statements = Statements::default();
        let start = statements.begin(0);
        let named = statements.way("y", start);
        statements.settle(["x", "y"].into_iter(), &[Way::Unnamed, named.clone()], 1);
        assert_eq!(statements.len(), 0, "{named:?} is not kept");
        assert!(statements.take_closing().is_empty());
    }

    #[test]
    fn a_new_generation_of_the_pool_forgets_every_statement() {
        let mut statements = Statements::default();
        let first = exchange(&mut statements, 0, &["a", "b"], ALL);
        let next = exchange(&mut statements, 1, &["a"], ALL);
        assert!(matches!(&next[0], Way::Prepare(name) if *name != first[0].name()), "{next:?}");
        let mut closed = statements.take_closing();
        closed.sort();
        let mut wanted = names(&first);
        wanted.sort();
        assert_eq!(closed, wanted);
        assert_eq!(statements.len(), 1);
        assert!(matches!(exchange(&mut statements, 1, &["a"], ALL)[0], Way::Bind(_)));
    }

    #[test]
    fn a_connection_which_forgets_closes_only_what_the_server_made() {
        let mut statements = Statements::default();
        let ways = exchange(&mut statements, 0, &["a"], ALL);
        let start = statements.begin(0);
        assert!(matches!(statements.way("b", start), Way::Prepare(_)));
        statements.forget();
        assert_eq!(statements.take_closing(), names(&ways));
        assert_eq!(statements.len(), 0);
    }

    #[test]
    fn only_a_refusal_before_the_bind_of_a_kept_statement_says_it_is_stale() {
        let bound = Way::Bind("am_x_1".to_owned());
        let prepared = Way::Prepare("am_x_2".to_owned());
        assert_eq!(Stale::of(&bound, true, "26000"), Some(Stale::Connection));
        assert_eq!(Stale::of(&bound, true, "0A000"), Some(Stale::Pool));
        assert_eq!(Stale::of(&prepared, true, "42P05"), Some(Stale::Connection));
        // What the statement did while it ran, or a value it can not take, is its own refusal.
        assert_eq!(Stale::of(&bound, false, "0A000"), None);
        assert_eq!(Stale::of(&bound, false, "26000"), None);
        assert_eq!(Stale::of(&bound, true, "22P02"), None);
        assert_eq!(Stale::of(&prepared, true, "26000"), None);
        assert_eq!(Stale::of(&prepared, true, "0A000"), None);
        assert_eq!(Stale::of(&Way::Unnamed, true, "26000"), None);
    }
}
