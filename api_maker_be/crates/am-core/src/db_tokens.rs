//! The users behind the tokens of database token generators, kept for a short while (`DBTokenCacheUtils`).
//!
//! A request with a token of a user of a table (`x-am-user-authorization`) needs the row of that user : to know
//! that the user still exists with the password the token was made for, and which groups it is in. The row is
//! the same for every request with that token until the table changes, so it is kept here and read again only
//! when
//!  - it is older than `dbTokenCache.ttlSeconds` (60 seconds unless set; `0` reads the table every time),
//!  - an API which writes ran on that table, in this process or in another one (the processes tell each other),
//!  - one of the collections of API Maker which take part in finding the row changed ([`TAKES_PART`]).
//!
//! The token itself is verified on every request before anything is looked up here : a row which is kept never
//! makes a token valid. Errors are never kept. Requests which arrive together for the same token share one
//! read, and the rows are handed out shared and never changed.
//!
//! Rows written outside API Maker (directly in the database) are seen once what is kept expires.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::future::Future;
use std::sync::Arc;
use std::time::{Duration, Instant};

use am_settings::DbTokenCache;
use bson::{Bson, Document};
use futures_util::FutureExt as _;
use futures_util::future::{BoxFuture, Shared};
use parking_lot::Mutex;

use crate::app::collection;
use crate::error::{Outcome, Thrown};

/// The collections of API Maker which take part in finding the user of a token : the account, the instance and
/// its connection, the schema of the table of the users, the secrets, the token generators, the settings of the
/// APIs of the table and the secret the tokens are signed with. A change of any of them drops everything.
pub const TAKES_PART: [&str; 7] = [
    collection::USERS,
    collection::INSTANCES,
    collection::SCHEMAS,
    collection::SECRETS,
    collection::AUTH_PROVIDERS,
    collection::INSTANCE_API_SETTINGS,
    collection::ROOT_USER_SETTINGS,
];

/// Tables whose changes are counted. Tables of token generators are few : this only keeps the count bounded,
/// whatever names arrive.
const MAX_TABLES: usize = 100_000;

/// The rows of the users one lookup found.
pub type Rows = Arc<Vec<Bson>>;

type Read = Shared<BoxFuture<'static, Outcome<Rows>>>;

/// What the rows of a lookup are kept under.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Key {
    /// The table the rows are of ([`table_key`]).
    pub table: String,
    /// Everything the answer of the database depends on ([`lookup_key`]).
    pub lookup: String,
}

struct Entry {
    rows: Rows,
    expires_at: Instant,
    table: String,
    /// When it was used last, as a count of uses.
    used: u64,
}

struct Pending {
    read: Read,
    id: u64,
    generation: u64,
    table_version: u64,
}

#[derive(Default)]
struct State {
    /// Counts [`DbTokens::clear`] : a read which started before is not kept.
    generation: u64,
    /// Counts uses and reads.
    ticks: u64,
    entries: HashMap<String, Entry>,
    /// The lookups in the order they were used : the first one is the one to drop when there are too many.
    by_use: BTreeMap<u64, String>,
    lookups_of_table: HashMap<String, HashSet<String>>,
    /// How often the rows of a table were dropped : a read which started before is not kept.
    table_versions: HashMap<String, u64>,
    pending: HashMap<String, Pending>,
    stats: Stats,
}

/// How the lookups were answered so far (`getStats`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Stats {
    /// From memory.
    pub hits: u64,
    /// By a read of the table.
    pub reads: u64,
    /// By a read another request had started.
    pub shared: u64,
    /// The lookups which are kept now.
    pub kept: usize,
}

/// The users which were read for tokens.
pub struct DbTokens {
    ttl: Duration,
    max_entries: usize,
    state: Mutex<State>,
}

impl std::fmt::Debug for DbTokens {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("DbTokens")
            .field("ttl", &self.ttl)
            .field("max_entries", &self.max_entries)
            .field("kept", &self.len())
            .finish()
    }
}

impl DbTokens {
    /// An empty memory with the settings of the installation.
    #[must_use]
    pub fn new(settings: &DbTokenCache) -> Self {
        let max_entries = usize::try_from(settings.max_entries).unwrap_or(usize::MAX).max(1);
        Self { ttl: Duration::from_secs(settings.ttl_seconds), max_entries, state: Mutex::default() }
    }

    /// The users of a lookup : from memory when the same lookup was done a moment ago, else what `read` gives.
    /// Without a key nothing is kept.
    ///
    /// The read runs to its end even when the request which started it goes away : another request may wait for
    /// it, and what it reads is kept.
    ///
    /// # Errors
    ///
    /// What `read` gives.
    pub async fn users<R>(self: &Arc<Self>, key: Option<Key>, read: impl FnOnce() -> R + Send) -> Outcome<Rows>
    where
        R: Future<Output = Outcome<Vec<Bson>>> + Send + 'static,
    {
        // `read` makes the read when it is needed : the future of a read is some thousands of bytes, and nearly every
        // request finds its user kept. It stands on the heap then, not in the future of who asks.
        let Some(key) = key.filter(|_| !self.ttl.is_zero()) else { return crate::boxed(read()).await.map(Arc::new) };
        let shared = {
            let mut state = self.state.lock();
            if let Some(rows) = state.fresh(&key.lookup) {
                state.stats.hits += 1;
                return Ok(rows);
            }
            // A read of the same lookup is joined only when nothing was dropped since it started.
            let (generation, table_version) = (state.generation, state.table_version(&key.table));
            let running = state
                .pending
                .get(&key.lookup)
                .filter(|pending| pending.generation == generation && pending.table_version == table_version)
                .map(|pending| pending.read.clone());
            match running {
                Some(read) => {
                    state.stats.shared += 1;
                    read
                }
                None => {
                    state.stats.reads += 1;
                    state.ticks += 1;
                    let id = state.ticks;
                    let (memory, of) = (Arc::clone(self), key.clone());
                    let reading = Box::pin(read());
                    let task = tokio::spawn(async move {
                        let rows = reading.await.map(Arc::new);
                        memory.done(&of, id, generation, table_version, rows.as_ref().ok());
                        rows
                    });
                    let read: Read = async move {
                        task.await
                            .unwrap_or_else(|_| Err(Thrown::exception("The user of the token could not be read.")))
                    }
                    .boxed()
                    .shared();
                    state.pending.insert(key.lookup, Pending { read: read.clone(), id, generation, table_version });
                    read
                }
            }
        };
        shared.await
    }

    /// A read is over : its rows are kept, unless something was dropped while it ran (the rows could have been
    /// read before the change).
    fn done(&self, key: &Key, id: u64, generation: u64, table_version: u64, rows: Option<&Rows>) {
        let mut state = self.state.lock();
        if state.pending.get(&key.lookup).is_some_and(|pending| pending.id == id) {
            state.pending.remove(&key.lookup);
        }
        let Some(rows) = rows else { return };
        if state.generation == generation && state.table_version(&key.table) == table_version {
            state.keep(key, Arc::clone(rows), self.ttl, self.max_entries);
        }
    }

    /// Drops the users which were read from a table (`removeTable`) : its rows changed.
    pub fn remove_table(&self, table: &str) {
        if table.is_empty() {
            return;
        }
        let mut state = self.state.lock();
        if state.table_versions.len() >= MAX_TABLES && !state.table_versions.contains_key(table) {
            state.clear();
            return;
        }
        *state.table_versions.entry(table.to_owned()).or_default() += 1;
        for lookup in state.lookups_of_table.remove(table).unwrap_or_default() {
            if let Some(entry) = state.entries.remove(&lookup) {
                state.by_use.remove(&entry.used);
            }
        }
    }

    /// Drops everything : something the lookups depend on changed.
    pub fn clear(&self) {
        self.state.lock().clear();
    }

    /// The number of lookups which are kept.
    #[must_use]
    pub fn len(&self) -> usize {
        self.state.lock().entries.len()
    }

    /// How the lookups were answered so far.
    #[must_use]
    pub fn stats(&self) -> Stats {
        let state = self.state.lock();
        Stats { kept: state.entries.len(), ..state.stats }
    }

    /// Whether nothing is kept.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

impl State {
    fn table_version(&self, table: &str) -> u64 {
        self.table_versions.get(table).copied().unwrap_or(0)
    }

    /// The rows kept for a lookup, when they are not too old. They count as used now.
    fn fresh(&mut self, lookup: &str) -> Option<Rows> {
        let entry = self.entries.get_mut(lookup)?;
        if entry.expires_at <= Instant::now() {
            self.remove(lookup);
            return None;
        }
        self.ticks += 1;
        let before = std::mem::replace(&mut entry.used, self.ticks);
        let rows = Arc::clone(&entry.rows);
        self.by_use.remove(&before);
        self.by_use.insert(self.ticks, lookup.to_owned());
        Some(rows)
    }

    fn keep(&mut self, key: &Key, rows: Rows, ttl: Duration, max_entries: usize) {
        self.remove(&key.lookup);
        // The lookups which were not used for the longest time make room.
        while self.entries.len() >= max_entries {
            let Some((_, oldest)) = self.by_use.pop_first() else { break };
            self.remove(&oldest);
        }
        self.ticks += 1;
        let entry = Entry { rows, expires_at: Instant::now() + ttl, table: key.table.clone(), used: self.ticks };
        self.entries.insert(key.lookup.clone(), entry);
        self.by_use.insert(self.ticks, key.lookup.clone());
        self.lookups_of_table.entry(key.table.clone()).or_default().insert(key.lookup.clone());
    }

    fn remove(&mut self, lookup: &str) {
        let Some(entry) = self.entries.remove(lookup) else { return };
        self.by_use.remove(&entry.used);
        if let Some(lookups) = self.lookups_of_table.get_mut(&entry.table) {
            lookups.remove(lookup);
            if lookups.is_empty() {
                self.lookups_of_table.remove(&entry.table);
            }
        }
    }

    fn clear(&mut self) {
        self.generation += 1;
        self.entries.clear();
        self.by_use.clear();
        self.lookups_of_table.clear();
        self.table_versions.clear();
    }
}

/// One name for a table, however it is written (`DBTokenCacheUtils.getTableKey`) : the instance, the table without
/// its schema and without quotes, in small letters. Several ways to write a table
/// which are read as one can only drop more than needed, never keep what is stale.
#[must_use]
pub fn table_key(user: &str, instance: &str, table: &str) -> Option<String> {
    let instance = instance.to_lowercase();
    let table: String = table.chars().filter(|letter| !matches!(letter, '[' | ']' | '"' | '`')).collect();
    let table = table.to_lowercase();
    let table = table.rsplit('.').next().unwrap_or_default();
    (!user.is_empty() && !instance.is_empty() && !table.is_empty()).then(|| format!("{user}|{instance}|{table}"))
}

/// Everything the answer of the database depends on, for one lookup.
#[derive(Debug, Clone, Copy)]
pub struct Lookup<'a> {
    /// The account, and its path.
    pub user: &'a str,
    #[allow(missing_docs, reason = "see user")]
    pub api_path: &'a str,
    /// The secret of the request.
    pub secret: &'a str,
    /// The token generator. Every change of a token generator drops what is kept, so its id says all of it.
    pub provider: &'a str,
    /// What the token says about its user : the columns the user is found with.
    pub login: &'a Document,
    /// The token was made by the admin panel, for testing.
    pub is_private: bool,
}

/// One text for a lookup (`getCacheKey`) : two lookups the database could answer differently never get the same
/// one. Every value is written with its type, and every object in the order of its keys.
#[must_use]
pub fn lookup_key(lookup: &Lookup<'_>) -> String {
    let Lookup { user, api_path, secret, provider, login, is_private } = lookup;
    let mut described = Vec::with_capacity(256);
    for part in [*user, *api_path, *secret, *provider, if *is_private { "true" } else { "false" }] {
        described.extend_from_slice(part.as_bytes());
        described.push(b'\n');
    }
    // Every column with the type of its value, then the value as JSON : `5` and `"5"` are two lookups.
    for (column, value) in *login {
        am_value::json::write_string(&mut described, column);
        described.push(b':');
        described.push(value.element_type() as u8);
        am_value::json::write_bson(&mut described, value);
        described.push(b'\n');
    }
    am_crypto::hash::sha256_hex(&described)
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use bson::{bson, doc};
    use tokio::sync::Notify;

    use super::*;

    fn memory(ttl_seconds: u64, max_entries: u64) -> Arc<DbTokens> {
        Arc::new(DbTokens::new(&DbTokenCache { ttl_seconds, max_entries }))
    }

    fn key(table: &str, lookup: &str) -> Option<Key> {
        Some(Key { table: table.to_owned(), lookup: lookup.to_owned() })
    }

    /// A read which counts how often it ran.
    fn read(reads: &Arc<AtomicUsize>, name: &'static str) -> impl Future<Output = Outcome<Vec<Bson>>> + Send + 'static {
        let reads = Arc::clone(reads);
        async move {
            reads.fetch_add(1, Ordering::SeqCst);
            Ok(vec![bson!({ "name": name })])
        }
    }

    #[tokio::test]
    async fn the_users_of_a_token_are_read_once() {
        let (memory, reads) = (memory(60, 10), Arc::new(AtomicUsize::new(0)));
        for _ in 0..3 {
            let rows = memory.users(key("u|mysql|users", "a"), || read(&reads, "ann")).await;
            assert_eq!(rows.map(|rows| rows.to_vec()), Ok(vec![bson!({ "name": "ann" })]));
        }
        assert_eq!(reads.load(Ordering::SeqCst), 1);
        // Another lookup is another read.
        let _ = memory.users(key("u|mysql|users", "b"), || read(&reads, "bob")).await;
        assert_eq!((reads.load(Ordering::SeqCst), memory.len()), (2, 2));
        assert_eq!(memory.stats(), Stats { hits: 2, reads: 2, shared: 0, kept: 2 });
    }

    #[tokio::test]
    async fn nothing_is_kept_without_a_key_or_without_a_time_to_keep_it() {
        let reads = Arc::new(AtomicUsize::new(0));
        let without_key = memory(60, 10);
        let never = memory(0, 10);
        for _ in 0..2 {
            let _ = without_key.users(None, || read(&reads, "ann")).await;
            let _ = never.users(key("u|mysql|users", "a"), || read(&reads, "ann")).await;
        }
        assert_eq!(reads.load(Ordering::SeqCst), 4);
        assert!(without_key.is_empty() && never.is_empty());
    }

    #[tokio::test]
    async fn requests_which_arrive_together_share_one_read() {
        let (memory, reads) = (memory(60, 10), Arc::new(AtomicUsize::new(0)));
        let gate = Arc::new(Notify::new());
        let slow = |gate: Arc<Notify>, reads: Arc<AtomicUsize>| async move {
            reads.fetch_add(1, Ordering::SeqCst);
            gate.notified().await;
            Ok(vec![bson!({ "name": "ann" })])
        };
        let first = tokio::spawn({
            let (memory, read) = (Arc::clone(&memory), slow(Arc::clone(&gate), Arc::clone(&reads)));
            async move { memory.users(key("u|mysql|users", "a"), move || read).await }
        });
        tokio::task::yield_now().await;
        let second = tokio::spawn({
            let (memory, read) = (Arc::clone(&memory), slow(Arc::clone(&gate), Arc::clone(&reads)));
            async move { memory.users(key("u|mysql|users", "a"), move || read).await }
        });
        tokio::task::yield_now().await;
        gate.notify_one();
        let (first, second) = (first.await.expect("no panic"), second.await.expect("no panic"));
        assert_eq!(first, second);
        assert_eq!(first.map(|rows| rows.len()), Ok(1));
        assert_eq!(reads.load(Ordering::SeqCst), 1);
        assert_eq!(memory.stats(), Stats { hits: 0, reads: 1, shared: 1, kept: 1 });
    }

    #[tokio::test]
    async fn a_read_goes_on_when_the_request_which_started_it_went_away() {
        let (memory, reads) = (memory(60, 10), Arc::new(AtomicUsize::new(0)));
        let gate = Arc::new(Notify::new());
        let slow = {
            let (gate, reads) = (Arc::clone(&gate), Arc::clone(&reads));
            async move {
                gate.notified().await;
                reads.fetch_add(1, Ordering::SeqCst);
                Ok(vec![bson!({ "name": "ann" })])
            }
        };
        let request = tokio::spawn({
            let memory = Arc::clone(&memory);
            async move { memory.users(key("u|mysql|users", "a"), move || slow).await }
        });
        tokio::task::yield_now().await;
        request.abort();
        let _ = request.await;
        gate.notify_one();
        for _ in 0..50 {
            if !memory.is_empty() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
        // What it read is kept : the next request does not read.
        let rows = memory.users(key("u|mysql|users", "a"), || read(&reads, "never read")).await;
        assert_eq!(rows.map(|rows| rows.to_vec()), Ok(vec![bson!({ "name": "ann" })]));
        assert_eq!(reads.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn a_changed_table_is_read_again() {
        let (memory, reads) = (memory(60, 10), Arc::new(AtomicUsize::new(0)));
        let _ = memory.users(key("u|mysql|users", "a"), || read(&reads, "ann")).await;
        let _ = memory.users(key("u|mysql|managers", "m"), || read(&reads, "max")).await;
        memory.remove_table("u|mysql|users");
        assert_eq!(memory.len(), 1);
        let _ = memory.users(key("u|mysql|users", "a"), || read(&reads, "ann")).await;
        let _ = memory.users(key("u|mysql|managers", "m"), || read(&reads, "max")).await;
        assert_eq!(reads.load(Ordering::SeqCst), 3);

        memory.clear();
        assert!(memory.is_empty());
        let _ = memory.users(key("u|mysql|managers", "m"), || read(&reads, "max")).await;
        assert_eq!(reads.load(Ordering::SeqCst), 4);
    }

    #[tokio::test]
    async fn what_was_read_while_the_table_changed_is_not_kept() {
        for clear in [false, true] {
            let memory = memory(60, 10);
            let gate = Arc::new(Notify::new());
            let slow = {
                let gate = Arc::clone(&gate);
                async move {
                    gate.notified().await;
                    Ok(vec![bson!({ "name": "before the change" })])
                }
            };
            let request = tokio::spawn({
                let memory = Arc::clone(&memory);
                async move { memory.users(key("u|mysql|users", "a"), move || slow).await }
            });
            tokio::task::yield_now().await;
            if clear {
                memory.clear();
            } else {
                memory.remove_table("u|mysql|users");
            }
            gate.notify_one();
            // The request which waited gets what was read : it asked before the change was known.
            assert_eq!(request.await.expect("no panic").map(|rows| rows.len()), Ok(1));
            assert!(memory.is_empty(), "clear : {clear}");
        }
    }

    #[tokio::test]
    async fn errors_are_not_kept() {
        let (memory, reads) = (memory(60, 10), Arc::new(AtomicUsize::new(0)));
        let failed = memory.users(key("u|mysql|users", "a"), || async { Err(Thrown::unauthorized("no")) }).await;
        assert_eq!(failed, Err(Thrown::unauthorized("no")));
        let rows = memory.users(key("u|mysql|users", "a"), || read(&reads, "ann")).await;
        assert_eq!(rows.map(|rows| rows.len()), Ok(1));
        assert_eq!(reads.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn users_which_are_too_old_are_read_again() {
        let reads = Arc::new(AtomicUsize::new(0));
        let memory = Arc::new(DbTokens { ttl: Duration::from_millis(20), max_entries: 10, state: Mutex::default() });
        let _ = memory.users(key("u|mysql|users", "a"), || read(&reads, "ann")).await;
        let _ = memory.users(key("u|mysql|users", "a"), || read(&reads, "ann")).await;
        assert_eq!(reads.load(Ordering::SeqCst), 1);
        tokio::time::sleep(Duration::from_millis(30)).await;
        let _ = memory.users(key("u|mysql|users", "a"), || read(&reads, "ann")).await;
        assert_eq!((reads.load(Ordering::SeqCst), memory.len()), (2, 1));
    }

    #[tokio::test]
    async fn the_lookup_which_was_not_used_for_the_longest_time_makes_room() {
        let (memory, reads) = (memory(60, 2), Arc::new(AtomicUsize::new(0)));
        let _ = memory.users(key("u|mysql|users", "a"), || read(&reads, "ann")).await;
        let _ = memory.users(key("u|mysql|users", "b"), || read(&reads, "bob")).await;
        let _ = memory.users(key("u|mysql|users", "a"), || read(&reads, "ann")).await; // used again
        let _ = memory.users(key("u|mysql|users", "c"), || read(&reads, "cat")).await; // "b" goes
        assert_eq!((reads.load(Ordering::SeqCst), memory.len()), (3, 2));
        let _ = memory.users(key("u|mysql|users", "a"), || read(&reads, "ann")).await;
        assert_eq!(reads.load(Ordering::SeqCst), 3);
        let _ = memory.users(key("u|mysql|users", "b"), || read(&reads, "bob")).await;
        assert_eq!(reads.load(Ordering::SeqCst), 4);
    }

    #[test]
    fn a_table_has_one_name_however_it_is_written() {
        assert_eq!(table_key("u", "MySql", "`Inventory`.`Users`").as_deref(), Some("u|mysql|users"));
        assert_eq!(table_key("u", "pg", "public.\"users\"").as_deref(), Some("u|pg|users"));
        assert_eq!(table_key("u", "pg", "users").as_deref(), Some("u|pg|users"));
        assert_eq!(table_key("u", "", "users"), None);
        assert_eq!(table_key("u", "pg", "dbo."), None);
    }

    #[test]
    fn lookups_the_database_could_answer_differently_have_different_keys() {
        let login = doc! { "name": "ann", "password": "amfp1:00" };
        let lookup =
            Lookup { user: "u", api_path: "test", secret: "s", provider: "p", login: &login, is_private: false };
        let key = lookup_key(&lookup);
        assert_eq!(key, lookup_key(&lookup));
        assert_eq!(key.len(), 64);

        let number = doc! { "name": 5 };
        let text = doc! { "name": "5" };
        let reordered = doc! { "password": "amfp1:00", "name": "ann" };
        let undefined = doc! { "name": Bson::Undefined };
        let missing = doc! {};
        let mut keys = vec![key];
        for login in [&number, &text, &reordered, &undefined, &missing] {
            keys.push(lookup_key(&Lookup { login, ..lookup }));
        }
        keys.push(lookup_key(&Lookup { is_private: true, ..lookup }));
        keys.push(lookup_key(&Lookup { provider: "q", ..lookup }));
        keys.push(lookup_key(&Lookup { secret: "", ..lookup }));
        keys.push(lookup_key(&Lookup { user: "v", ..lookup }));
        let distinct: HashSet<&String> = keys.iter().collect();
        assert_eq!(distinct.len(), keys.len());
    }
}
