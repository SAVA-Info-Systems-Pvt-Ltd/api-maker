//! What was read from API Maker's own collections, kept in memory.
//!
//! A request resolves a user, an instance, a schema, settings and hooks : around twenty reads of documents which
//! change when an administrator saves something, that is, almost never. Reads are cached per collection, and a
//! collection is dropped as a whole the moment anything in it is written, by this process or by another one (see
//! [`events`](crate::events)).
//!
//! A read which started before an invalidation must not be cached after it : it may hold what was true before the
//! write. Every collection therefore counts its invalidations, a reader notes the count before it reads
//! ([`MetaCache::generation`]) and hands it back when it stores ([`MetaCache::insert`]), which stores nothing if
//! the count moved.
//!
//! What is kept has a size ([`Limits`]). Many reads are asked with what a caller sent (the account of a path, the
//! email of a sign in), and a caller who sends a new one with every request would otherwise make the cache as large
//! as it likes : a collection keeps so many answers and no more, the ones which are asked for staying before the
//! ones nobody asked for again ([`Shelf`]). The answers which found nothing are kept apart from the ones which found
//! something, fewer of them and for a short while : nearly every one a caller can make up is one of those, and none
//! of them pushes out what the requests of everybody else are answered with.

use std::collections::{HashMap, VecDeque};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use bson::Document;
use parking_lot::RwLock;

/// The maps of the cache : read on every request, by keys which are no secret to anyone.
type Map<K, V> = HashMap<K, V, foldhash::fast::RandomState>;

/// Collections which are written too often for caching to pay off, or whose reads must always be current.
const NEVER_CACHED: [&str; 5] =
    ["am_logs", "am_admin_dashboards", "am_schedulers", "am_system_logs", "am_index_create_logs"];

/// A cached answer.
#[derive(Debug, Clone, PartialEq)]
pub enum Cached {
    /// The answer of a read for one document. `None` is an answer too : nothing matched.
    One(Option<Arc<Document>>),
    /// The answer of a read for several documents.
    Many(Arc<[Arc<Document>]>),
}

impl Cached {
    /// Whether the read found nothing : no document, or none in the list.
    #[must_use]
    pub fn is_nothing(&self) -> bool {
        match self {
            Self::One(document) => document.is_none(),
            Self::Many(documents) => documents.is_empty(),
        }
    }
}

/// How much of a collection is kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// The answers which found something : the documents of a collection under the filters they are asked with. An
    /// installation has some thousands of them when it is large.
    pub found: usize,
    /// The answers which found nothing. A request asks for some which are not there (a hook of its table, settings
    /// of its API, a secret), the same ones every time it comes; whatever else is here is what callers made up.
    pub not_found: usize,
    /// How long an answer which found nothing is kept : what a caller made up does not stay, and what was not there
    /// is looked for again after a while, whether or not anybody said it was written meanwhile.
    pub not_found_for: Duration,
    /// The longest key an answer is kept under, in bytes : a filter with a text of half a megabyte in it is
    /// answered, and not kept.
    pub longest_key: usize,
}

impl Default for Limits {
    /// Room for a large installation (every table of some thousands with its APIs), and no more than some tens of
    /// megabytes a collection when every key is as long as a key may be.
    fn default() -> Self {
        Self { found: 65_536, not_found: 16_384, not_found_for: Duration::from_secs(300), longest_key: 1_024 }
    }
}

/// An answer on a shelf.
#[derive(Debug)]
struct Kept {
    answer: Cached,
    /// Asked for since its turn to go came last.
    asked: AtomicBool,
    /// When it is too old to be served, for an answer which is kept for a while only.
    until: Option<Instant>,
}

/// Answers by their keys, no more than a number of them.
///
/// When there is no room for one more, the answers go in the order they came, but for the ones which were asked for
/// since their turn came last : those stay for another round. What every request asks for stays, whatever is put
/// next to it, and what was asked for once goes first (the « second chance » of a clock : one bit an answer, set by
/// a read without a lock of its own, and no order to keep on a read).
#[derive(Debug)]
struct Shelf {
    most: usize,
    kept_for: Option<Duration>,
    answers: Map<Arc<str>, Kept>,
    /// The keys in the order of their turns to go, each once.
    turns: VecDeque<Arc<str>>,
}

impl Shelf {
    fn new(most: usize, kept_for: Option<Duration>) -> Self {
        Self { most, kept_for, answers: Map::default(), turns: VecDeque::new() }
    }

    fn get(&self, key: &str) -> Option<Cached> {
        let kept = self.answers.get(key)?;
        if kept.until.is_some_and(|until| until <= Instant::now()) {
            return None;
        }
        // Written only when it changes : an answer every request asks for is read by every thread at once, and a
        // write would take its line of the cache from all of them each time.
        if !kept.asked.load(Ordering::Relaxed) {
            kept.asked.store(true, Ordering::Relaxed);
        }
        Some(kept.answer.clone())
    }

    fn put(&mut self, key: String, answer: Cached) {
        if self.most == 0 {
            return;
        }
        let now = Instant::now();
        let until = self.kept_for.map(|kept_for| now + kept_for);
        if let Some(kept) = self.answers.get_mut(key.as_str()) {
            kept.answer = answer;
            kept.until = until;
            return;
        }
        while self.answers.len() >= self.most {
            let Some(turn) = self.turns.pop_front() else { break };
            let stays = self.answers.get_mut(&turn).is_some_and(|kept| {
                let asked = std::mem::take(kept.asked.get_mut());
                asked && !kept.until.is_some_and(|until| until <= now)
            });
            if stays {
                self.turns.push_back(turn);
            } else {
                self.answers.remove(&turn);
            }
        }
        let key: Arc<str> = Arc::from(key);
        self.turns.push_back(Arc::clone(&key));
        self.answers.insert(key, Kept { answer, asked: AtomicBool::new(false), until });
    }

    fn len(&self) -> usize {
        self.answers.len()
    }
}

#[derive(Debug)]
struct Collection {
    /// Invalidations so far.
    generation: u64,
    /// The answers which found something.
    found: Shelf,
    /// The answers which found nothing.
    not_found: Shelf,
}

impl Collection {
    fn new(limits: &Limits) -> Self {
        Self {
            generation: 0,
            found: Shelf::new(limits.found, None),
            not_found: Shelf::new(limits.not_found, Some(limits.not_found_for)),
        }
    }

    /// Drops every answer : what is read from now on is of another generation.
    fn invalidate(&mut self, limits: &Limits) {
        self.generation += 1;
        self.found = Shelf::new(limits.found, None);
        self.not_found = Shelf::new(limits.not_found, Some(limits.not_found_for));
    }
}

/// What is told when a collection is dropped (its name), or all of them are (`None`).
type Listener = Box<dyn Fn(Option<&str>) + Send + Sync>;

/// What is told when another process says that the rows of a table of an instance changed : the name the
/// processes have for that table.
type TableListener = Box<dyn Fn(&str) + Send + Sync>;
type SandboxListener = Box<dyn Fn(&str) + Send + Sync>;
type PoolListener = Box<dyn Fn(&str) + Send + Sync>;
type PageListener = Box<dyn Fn(Option<&str>, &[String]) + Send + Sync>;

/// The cache of every collection.
pub struct MetaCache {
    /// How much of each collection is kept.
    limits: Limits,
    collections: RwLock<Map<String, Collection>>,
    /// Off while this process can not hear the invalidations of the others : nothing is served or stored then.
    enabled: AtomicBool,
    /// Who else keeps something which follows from the collections.
    listeners: RwLock<Vec<Listener>>,
    /// Who keeps something which follows from the rows of tables of instances.
    table_listeners: RwLock<Vec<TableListener>>,
    /// Who keeps something about the database servers of the instances.
    pool_listeners: RwLock<Vec<PoolListener>>,
    /// Who keeps something about the sandboxes of the accounts.
    sandbox_listeners: RwLock<Vec<SandboxListener>>,
    /// Who keeps pages of websites.
    page_listeners: RwLock<Vec<PageListener>>,
}

impl std::fmt::Debug for MetaCache {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("MetaCache")
            .field("collections", &self.collections)
            .field("enabled", &self.enabled)
            .field("listeners", &self.listeners.read().len())
            .finish()
    }
}

impl Default for MetaCache {
    fn default() -> Self {
        Self::with_limits(Limits::default())
    }
}

impl MetaCache {
    /// An empty cache.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// An empty cache which keeps so much of each collection.
    #[must_use]
    pub fn with_limits(limits: Limits) -> Self {
        Self {
            limits,
            collections: RwLock::default(),
            enabled: AtomicBool::new(true),
            listeners: RwLock::default(),
            table_listeners: RwLock::default(),
            pool_listeners: RwLock::default(),
            sandbox_listeners: RwLock::default(),
            page_listeners: RwLock::default(),
        }
    }

    /// How much of each collection is kept.
    #[must_use]
    pub fn limits(&self) -> Limits {
        self.limits
    }

    /// Turns the cache off or on. Off, every read goes to the database : used while the events of the other
    /// processes can not be heard, when cached data could be stale without anyone saying so. Turning it on again
    /// starts from an empty cache.
    pub fn set_enabled(&self, enabled: bool) {
        self.invalidate_all();
        self.enabled.store(enabled, Ordering::Release);
    }

    /// Whether answers are served and stored.
    #[must_use]
    pub fn is_enabled(&self) -> bool {
        self.enabled.load(Ordering::Acquire)
    }

    /// Whether reads of this collection are cached at all.
    #[must_use]
    pub fn is_cacheable(collection: &str) -> bool {
        !collection.is_empty() && !NEVER_CACHED.contains(&collection)
    }

    /// The cached answer for `key`, when there is one.
    #[must_use]
    pub fn get(&self, collection: &str, key: &str) -> Option<Cached> {
        if !self.is_enabled() {
            return None;
        }
        let collections = self.collections.read();
        let kept = collections.get(collection)?;
        kept.found.get(key).or_else(|| kept.not_found.get(key))
    }

    /// How often the collection was invalidated. Note it before a read, and pass it to [`MetaCache::insert`].
    #[must_use]
    pub fn generation(&self, collection: &str) -> u64 {
        self.collections.read().get(collection).map_or(0, |collection| collection.generation)
    }

    /// Stores an answer which was read while the collection was at `generation`. Returns `false`, and stores
    /// nothing, when the collection was invalidated since, or is never cached, or the key is longer than a key
    /// may be ([`Limits::longest_key`]).
    ///
    /// An answer which found nothing goes with the others which did not, where it is kept for a while only, and
    /// one which is stored where there is no room makes an older one go ([`Limits`]).
    pub fn insert(&self, collection: &str, key: String, answer: Cached, generation: u64) -> bool {
        if !Self::is_cacheable(collection) || !self.is_enabled() || key.len() > self.limits.longest_key {
            return false;
        }
        let mut collections = self.collections.write();
        let entry = collections.entry(collection.to_owned()).or_insert_with(|| Collection::new(&self.limits));
        if entry.generation != generation {
            return false;
        }
        // A read asks the answers which found something first : a « nothing » which is kept next to a document of
        // the same key (it was read when the document was not there yet, and is too old to be served by now) never
        // hides it.
        if answer.is_nothing() {
            entry.not_found.put(key, answer);
        } else {
            entry.found.put(key, answer);
        }
        true
    }

    /// Drops every answer of one collection.
    pub fn invalidate(&self, collection: &str) {
        {
            let mut collections = self.collections.write();
            let entry = collections.entry(collection.to_owned()).or_insert_with(|| Collection::new(&self.limits));
            entry.invalidate(&self.limits);
        }
        self.tell(Some(collection));
    }

    /// Drops every answer of every collection.
    pub fn invalidate_all(&self) {
        for collection in self.collections.write().values_mut() {
            collection.invalidate(&self.limits);
        }
        self.tell(None);
    }

    /// Calls `listener` whenever the answers of a collection are dropped, with its name, or with `None` when
    /// the answers of all collections are : for what is kept elsewhere and follows from the collections, such
    /// as the connections to the databases of the instances.
    pub fn on_invalidate(&self, listener: impl Fn(Option<&str>) + Send + Sync + 'static) {
        self.listeners.write().push(Box::new(listener));
    }

    fn tell(&self, collection: Option<&str>) {
        for listener in self.listeners.read().iter() {
            listener(collection);
        }
    }

    /// Calls `listener` whenever another process says that the rows of a table of an instance changed, with the
    /// name the processes have for that table : for what is kept of such rows (the users behind the tokens of a
    /// database token generator).
    pub fn on_table_changed(&self, listener: impl Fn(&str) + Send + Sync + 'static) {
        self.table_listeners.write().push(Box::new(listener));
    }

    /// Another process said that the rows of a table changed.
    pub fn table_changed(&self, table: &str) {
        for listener in self.table_listeners.read().iter() {
            listener(table);
        }
    }

    /// Calls `listener` whenever a process says that the connections to the database server of an instance are
    /// to be made anew, with the id of the instance : for what is kept about those servers.
    pub fn on_pools_destroyed(&self, listener: impl Fn(&str) + Send + Sync + 'static) {
        self.pool_listeners.write().push(Box::new(listener));
    }

    /// A process said that the connections to the database server of an instance are to be made anew.
    pub fn pools_destroyed(&self, instance: &str) {
        for listener in self.pool_listeners.read().iter() {
            listener(instance);
        }
    }

    /// Calls `listener` whenever a process says that the sandboxes of an account are to be made anew
    /// (`REMOVE_SANDBOX_OF_ADMIN_USER`), with the id of the account.
    pub fn on_sandboxes_removed(&self, listener: impl Fn(&str) + Send + Sync + 'static) {
        self.sandbox_listeners.write().push(Box::new(listener));
    }

    /// A process said that the sandboxes of an account are to be made anew.
    pub fn sandboxes_removed(&self, account: &str) {
        for listener in self.sandbox_listeners.read().iter() {
            listener(account);
        }
    }

    /// Calls `listener` whenever another process says that kept pages of an SSR website are to be dropped
    /// ([`crate::events::PAGES_DROPPED`]) : with the id of the website and the tags of the pages, or without one for
    /// every page.
    pub fn on_pages_dropped(&self, listener: impl Fn(Option<&str>, &[String]) + Send + Sync + 'static) {
        self.page_listeners.write().push(Box::new(listener));
    }

    /// Another process said that the kept pages of a website with one of these tags are to be dropped, or every one.
    pub fn pages_dropped(&self, website: Option<&str>, tags: &[String]) {
        for listener in self.page_listeners.read().iter() {
            listener(website, tags);
        }
    }

    /// Number of cached answers, over all collections : the ones which found something and the ones which did not.
    #[must_use]
    pub fn len(&self) -> usize {
        self.collections.read().values().map(|collection| collection.found.len() + collection.not_found.len()).sum()
    }

    /// Number of cached answers of one collection : the ones which found something, and the ones which did not.
    #[must_use]
    pub fn len_of(&self, collection: &str) -> (usize, usize) {
        self.collections
            .read()
            .get(collection)
            .map_or((0, 0), |collection| (collection.found.len(), collection.not_found.len()))
    }

    /// `true` when nothing is cached.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

#[cfg(test)]
mod tests {
    use bson::doc;

    use super::*;

    fn one(name: &str) -> Cached {
        Cached::One(Some(Arc::new(doc! { "name": name })))
    }

    #[test]
    fn an_answer_is_served_until_its_collection_is_invalidated() {
        let cache = MetaCache::new();
        assert_eq!(cache.get("am_users", "k"), None);

        let generation = cache.generation("am_users");
        assert!(cache.insert("am_users", "k".to_owned(), one("a"), generation));
        assert_eq!(cache.get("am_users", "k"), Some(one("a")));
        assert_eq!(cache.get("am_users", "other"), None);
        assert_eq!(cache.get("am_secrets", "k"), None);
        assert_eq!(cache.len(), 1);

        cache.invalidate("am_users");
        assert_eq!(cache.get("am_users", "k"), None);
        assert!(cache.is_empty());
    }

    #[test]
    fn listeners_hear_what_is_dropped() {
        let heard: Arc<parking_lot::Mutex<Vec<Option<String>>>> = Arc::default();
        let cache = MetaCache::new();
        let notes = Arc::clone(&heard);
        cache.on_invalidate(move |collection| notes.lock().push(collection.map(str::to_owned)));

        cache.invalidate("am_instances");
        cache.invalidate_all();
        cache.set_enabled(false);
        assert_eq!(*heard.lock(), [Some("am_instances".to_owned()), None, None]);
    }

    #[test]
    fn nothing_matched_is_an_answer() {
        let cache = MetaCache::new();
        assert!(cache.insert("am_users", "k".to_owned(), Cached::One(None), 0));
        assert_eq!(cache.get("am_users", "k"), Some(Cached::One(None)));
    }

    #[test]
    fn a_read_from_before_an_invalidation_is_not_stored() {
        let cache = MetaCache::new();
        let before = cache.generation("am_users");
        cache.invalidate("am_users"); // a write happened while the read was on its way.
        assert!(!cache.insert("am_users", "k".to_owned(), one("stale"), before));
        assert_eq!(cache.get("am_users", "k"), None);

        let after = cache.generation("am_users");
        assert_ne!(before, after);
        assert!(cache.insert("am_users", "k".to_owned(), one("fresh"), after));
        assert_eq!(cache.get("am_users", "k"), Some(one("fresh")));
    }

    #[test]
    fn invalidating_one_collection_leaves_the_others() {
        let cache = MetaCache::new();
        assert!(cache.insert("am_users", "k".to_owned(), one("user"), 0));
        assert!(cache.insert("am_secrets", "k".to_owned(), one("secret"), 0));
        cache.invalidate("am_users");
        assert_eq!(cache.get("am_users", "k"), None);
        assert_eq!(cache.get("am_secrets", "k"), Some(one("secret")));

        let secrets_before = cache.generation("am_secrets");
        cache.invalidate_all();
        assert!(cache.is_empty());
        assert!(!cache.insert("am_secrets", "k".to_owned(), one("stale"), secrets_before));
    }

    #[test]
    fn collections_written_all_the_time_are_never_cached() {
        let cache = MetaCache::new();
        for collection in NEVER_CACHED {
            assert!(!MetaCache::is_cacheable(collection));
            assert!(!cache.insert(collection, "k".to_owned(), one("x"), 0));
            assert_eq!(cache.get(collection, "k"), None);
        }
        assert!(MetaCache::is_cacheable("am_users"));
        assert!(!MetaCache::is_cacheable(""));
    }

    #[test]
    fn a_cache_which_is_off_serves_and_stores_nothing() {
        let cache = MetaCache::new();
        assert!(cache.insert("am_users", "k".to_owned(), one("a"), 0));

        cache.set_enabled(false);
        assert!(!cache.is_enabled());
        assert_eq!(cache.get("am_users", "k"), None);
        let generation = cache.generation("am_users");
        assert!(!cache.insert("am_users", "k".to_owned(), one("b"), generation));

        cache.set_enabled(true);
        assert_eq!(cache.get("am_users", "k"), None, "it starts empty");
        let generation = cache.generation("am_users");
        assert!(cache.insert("am_users", "k".to_owned(), one("c"), generation));
        assert_eq!(cache.get("am_users", "k"), Some(one("c")));
    }

    fn nothing() -> Cached {
        Cached::One(None)
    }

    /// A cache which keeps a few answers of each kind, the ones which found nothing for `not_found_for`.
    fn small(found: usize, not_found: usize, not_found_for: Duration) -> MetaCache {
        MetaCache::with_limits(Limits { found, not_found, not_found_for, longest_key: 64 })
    }

    #[test]
    fn a_collection_keeps_no_more_answers_than_it_may() {
        let cache = small(3, 2, Duration::from_secs(60));
        for name in ["a", "b", "c", "d", "e"] {
            assert!(cache.insert("am_users", name.to_owned(), one(name), 0));
        }
        assert_eq!(cache.len_of("am_users"), (3, 0));
        // The answers went in the order they came : nobody had asked for them again.
        assert_eq!((cache.get("am_users", "a"), cache.get("am_users", "b")), (None, None));
        for name in ["c", "d", "e"] {
            assert_eq!(cache.get("am_users", name), Some(one(name)), "{name}");
        }
        // Another collection has room of its own.
        for name in ["a", "b", "c", "d"] {
            assert!(cache.insert("am_secrets", name.to_owned(), one(name), 0));
        }
        assert_eq!((cache.len_of("am_secrets"), cache.len_of("am_users"), cache.len()), ((3, 0), (3, 0), 6));
        // An answer stored again under its key takes no second place.
        assert!(cache.insert("am_users", "e".to_owned(), one("e again"), 0));
        assert_eq!((cache.len_of("am_users"), cache.get("am_users", "e")), ((3, 0), Some(one("e again"))));
    }

    #[test]
    fn what_is_asked_for_stays_when_room_is_made() {
        let cache = small(3, 2, Duration::from_secs(60));
        for name in ["hot", "b", "c"] {
            assert!(cache.insert("am_users", name.to_owned(), one(name), 0));
        }
        // Every request asks for one answer; new ones come and go around it.
        for round in 0..50 {
            assert_eq!(cache.get("am_users", "hot"), Some(one("hot")), "round {round}");
            let name = format!("made-up-{round}");
            assert!(cache.insert("am_users", name.clone(), one(&name), 0));
            assert_eq!(cache.len_of("am_users").0, 3);
        }
        assert_eq!(cache.get("am_users", "hot"), Some(one("hot")));
        assert_eq!((cache.get("am_users", "b"), cache.get("am_users", "made-up-0")), (None, None));
        // Once nobody asks for it any more, it goes like the others.
        for round in 0..4 {
            let name = format!("later-{round}");
            assert!(cache.insert("am_users", name.clone(), one(&name), 0));
        }
        assert_eq!(cache.get("am_users", "hot"), None);
    }

    #[test]
    fn what_found_nothing_is_kept_apart_and_for_a_while() {
        let cache = small(3, 2, Duration::from_millis(40));
        for name in ["a", "b", "c"] {
            assert!(cache.insert("am_users", name.to_owned(), one(name), 0));
        }
        // Answers which found nothing take none of the room of the ones which found something : an empty list is
        // one of them, like no document.
        let none: Arc<[Arc<Document>]> = Vec::new().into();
        assert!(Cached::Many(Arc::clone(&none)).is_nothing() && nothing().is_nothing() && !one("a").is_nothing());
        for (round, answer) in [nothing(), Cached::Many(none), nothing(), nothing()].into_iter().enumerate() {
            assert!(cache.insert("am_users", format!("nobody-{round}"), answer, 0));
        }
        assert_eq!(cache.len_of("am_users"), (3, 2));
        for name in ["a", "b", "c"] {
            assert_eq!(cache.get("am_users", name), Some(one(name)), "{name}");
        }
        assert_eq!((cache.get("am_users", "nobody-0"), cache.get("am_users", "nobody-1")), (None, None));
        assert_eq!(cache.get("am_users", "nobody-3"), Some(nothing()));
        // After a while they are looked for again, whether or not anybody said the collection was written.
        std::thread::sleep(Duration::from_millis(60));
        assert_eq!((cache.get("am_users", "nobody-2"), cache.get("am_users", "nobody-3")), (None, None));
        assert_eq!(cache.get("am_users", "a"), Some(one("a")), "what was found stays");
        // What is read again takes the place of what was too old.
        assert!(cache.insert("am_users", "nobody-3".to_owned(), nothing(), 0));
        assert_eq!((cache.get("am_users", "nobody-3"), cache.len_of("am_users")), (Some(nothing()), (3, 2)));
        // A document found where nothing was is the answer from then on.
        assert!(cache.insert("am_users", "nobody-3".to_owned(), one("somebody"), 0));
        assert_eq!(cache.get("am_users", "nobody-3"), Some(one("somebody")));
    }

    /// A caller sends an email or the path of an account nobody has, another one with every request : each was an
    /// answer kept for good.
    #[test]
    fn a_caller_who_makes_up_keys_does_not_make_the_cache_grow() {
        let limits = Limits { found: 100, not_found: 50, ..Limits::default() };
        let cache = MetaCache::with_limits(limits);
        for account in 0..100 {
            assert!(cache.insert("am_users", format!("account-{account}"), one("an account"), 0));
        }
        for made_up in 0..100_000 {
            assert!(cache.insert("am_users", format!("onef7:apiPaths12:made-up-{made_up}"), nothing(), 0));
            // The requests of everybody else go on meanwhile.
            if made_up % 1000 == 0 {
                assert_eq!(cache.get("am_users", "account-7"), Some(one("an account")));
            }
        }
        assert_eq!(cache.len_of("am_users"), (100, 50));
        assert_eq!(cache.len(), 150);
        for account in 0..100 {
            assert_eq!(cache.get("am_users", &format!("account-{account}")), Some(one("an account")), "{account}");
        }
        // What is as long as no key is, is answered and not kept : a megabyte sent as an email is not kept a
        // thousand times.
        let long = "x".repeat(limits.longest_key + 1);
        assert!(!cache.insert("am_users", long.clone(), nothing(), 0));
        assert!(!cache.insert("am_users", long.clone(), one("found"), 0));
        assert_eq!((cache.get("am_users", &long), cache.len()), (None, 150));
        assert!(cache.insert("am_users", "x".repeat(limits.longest_key), nothing(), 0));
    }

    #[test]
    fn a_shelf_without_room_keeps_nothing() {
        let cache = small(2, 0, Duration::from_secs(60));
        assert!(cache.insert("am_users", "k".to_owned(), nothing(), 0));
        assert_eq!((cache.get("am_users", "k"), cache.len()), (None, 0));
        assert!(cache.insert("am_users", "k".to_owned(), one("a"), 0));
        assert_eq!(cache.get("am_users", "k"), Some(one("a")));
    }

    #[test]
    fn an_invalidation_drops_what_found_nothing_too() {
        let cache = small(3, 3, Duration::from_secs(60));
        assert!(cache.insert("am_users", "somebody".to_owned(), one("a"), 0));
        assert!(cache.insert("am_users", "nobody".to_owned(), nothing(), 0));
        assert_eq!(cache.len_of("am_users"), (1, 1));
        cache.invalidate("am_users");
        assert_eq!((cache.len_of("am_users"), cache.get("am_users", "nobody")), ((0, 0), None));
        // And the room is the same after as before.
        let generation = cache.generation("am_users");
        for round in 0..10 {
            assert!(cache.insert("am_users", format!("nobody-{round}"), nothing(), generation));
        }
        assert_eq!(cache.len_of("am_users"), (0, 3));
        assert_eq!(cache.limits().not_found, 3);
    }

    #[test]
    fn lists_are_shared_not_copied() {
        let cache = MetaCache::new();
        let documents: Arc<[Arc<Document>]> = vec![Arc::new(doc! { "a": 1 }), Arc::new(doc! { "a": 2 })].into();
        assert!(cache.insert("am_groups", "k".to_owned(), Cached::Many(Arc::clone(&documents)), 0));
        let Some(Cached::Many(cached)) = cache.get("am_groups", "k") else { panic!("a list was cached") };
        assert!(Arc::ptr_eq(&cached, &documents));
    }
}
