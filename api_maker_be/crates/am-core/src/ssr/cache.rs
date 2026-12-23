//! The answers of pages which say they are kept (`config.cache`), in the memory of this process.
//!
//! An answer is kept as it was rendered : its markers are written for each request (the CSRF token of the visitor
//! differs), with the nonce it was kept with (its page and its CSP have to agree). It is kept for everyone
//! (`scope: 'public'`, anonymous visitors only), or for one visitor (`scope: 'user'`), under the version of its
//! website : a save of the website makes every kept answer of it stale at once. `ctx.revalidate('products')` drops
//! the answers of the pages with that tag, on every server ([`crate::events::Publisher::pages_dropped`]).
//!
//! An answer takes a while to be made, and what it shows can change meanwhile. So who finds none is given its making
//! ([`Making`]) : what drops the answers of a tag is told to the ones which are being made too, and those are not kept.
//!
//! What is kept has a size in all (`ssr.cacheMb`) : past it, the answers used longest ago go.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

use parking_lot::Mutex;

/// A kept answer.
#[derive(Debug)]
pub struct Kept {
    /// Its status.
    pub status: u16,
    /// Its headers, but the ones made for each request.
    pub headers: Vec<(String, String)>,
    /// Its body, its markers not written.
    pub body: bytes::Bytes,
    /// The nonce it was rendered with.
    pub nonce: String,
    /// When it was kept.
    pub at: Instant,
    /// How long it is fresh.
    pub fresh: Duration,
    /// How long after that it is still sent while a new one is made.
    pub stale: Duration,
    /// Its tags.
    pub tags: Vec<String>,
    /// The id of its website.
    pub site: String,
    /// Browsers and what stands between may keep it for everybody (`cache-control: public`).
    pub for_anybody: bool,
}

impl Kept {
    /// Whether it is fresh, stale (sent, and made anew), or too old.
    #[must_use]
    pub fn age(&self, now: Instant) -> Age {
        let age = now.saturating_duration_since(self.at);
        if age < self.fresh {
            Age::Fresh
        } else if age < self.fresh + self.stale {
            Age::Stale
        } else {
            Age::Old
        }
    }

    fn size(&self) -> usize {
        self.body.len() + self.headers.iter().map(|(name, value)| name.len() + value.len()).sum::<usize>() + 256
    }
}

/// How old a kept answer is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Age {
    /// Sent as it is.
    Fresh,
    /// Sent while a new one is made.
    Stale,
    /// Made anew.
    Old,
}

/// The kept answers of every website of this process.
#[derive(Debug)]
pub struct Pages {
    inner: Mutex<Inner>,
    budget: usize,
}

#[derive(Debug, Default)]
struct Inner {
    entries: HashMap<String, (Arc<Kept>, Instant)>,
    size: usize,
    /// The keys of the answers of a tag of a website.
    tags: HashMap<(String, String), HashSet<String>>,
    /// The answers which are being made, each by its number.
    renders: HashMap<u64, Render>,
    /// How many were begun.
    begun: u64,
    /// The keys whose answers are being made anew : one request makes it, the others are sent the stale one.
    anew: HashSet<String>,
}

/// What an answer which is being made will be kept with.
#[derive(Debug)]
struct Render {
    site: String,
    tags: Vec<String>,
    /// A tag of it was dropped since it was begun : what it holds can be what was there before.
    is_dropped: bool,
}

/// What there is under a key.
#[derive(Debug)]
pub enum Found {
    /// The answer which was kept.
    Kept(Arc<Kept>),
    /// None which can be sent : it is made, and kept.
    Making(Making),
}

/// An answer which is being made, to be kept. However that ends, the next request can make it again.
#[derive(Debug)]
pub struct Making {
    pages: Arc<Pages>,
    key: String,
    number: u64,
    /// The answer of before, for one which is made anew.
    before: Option<Arc<Kept>>,
}

impl Making {
    /// The answer of before, which the others are sent while this one is made. It is better than an error.
    #[must_use]
    pub fn before(&self) -> Option<Arc<Kept>> {
        self.before.clone()
    }

    /// Keeps the answer. `false` when it can not be : a tag of it was dropped since it was begun, or it is too large.
    pub fn keep(self, kept: Kept) -> bool {
        let mut inner = self.pages.inner.lock();
        let is_as_begun = inner.renders.get(&self.number).is_some_and(|render| !render.is_dropped);
        // (An answer which was kept meanwhile was begun later or at the same time : it is at least as good.)
        is_as_begun && inner.put(self.key.clone(), kept, self.pages.budget)
    }

    /// The answer is for the one who asked only. The one of before is no answer any more.
    pub fn leave_out(self) {
        self.pages.inner.lock().remove(&self.key);
    }
}

impl Drop for Making {
    fn drop(&mut self) {
        let mut inner = self.pages.inner.lock();
        inner.renders.remove(&self.number);
        if self.before.is_some() {
            inner.anew.remove(&self.key);
        }
    }
}

impl Inner {
    fn put(&mut self, key: String, kept: Kept, budget: usize) -> bool {
        self.remove(&key);
        let size = kept.size();
        if size > budget / 4 {
            return false;
        }
        for tag in &kept.tags {
            self.tags.entry((kept.site.clone(), tag.clone())).or_default().insert(key.clone());
        }
        self.entries.insert(key, (Arc::new(kept), Instant::now()));
        self.size += size;
        while self.size > budget {
            let oldest = self.entries.iter().min_by_key(|(_, (_, used))| *used).map(|(key, _)| key.clone());
            if !oldest.is_some_and(|oldest| self.remove(&oldest)) {
                break;
            }
        }
        true
    }

    /// Takes an answer away, and its key out of its tags.
    fn remove(&mut self, key: &str) -> bool {
        let Some((old, _)) = self.entries.remove(key) else { return false };
        self.size = self.size.saturating_sub(old.size());
        for tag in &old.tags {
            let tag = (old.site.clone(), tag.clone());
            if let Some(keys) = self.tags.get_mut(&tag) {
                keys.remove(key);
                if keys.is_empty() {
                    self.tags.remove(&tag);
                }
            }
        }
        true
    }

    /// Says to the answers which are being made that what they show changed.
    fn drop_renders(&mut self, is_one: impl Fn(&Render) -> bool) {
        for render in self.renders.values_mut() {
            render.is_dropped = render.is_dropped || is_one(render);
        }
    }
}

impl Pages {
    /// A cache of this many bytes.
    #[must_use]
    pub fn new(budget: usize) -> Self {
        Self { inner: Mutex::new(Inner::default()), budget }
    }

    /// The answer kept under a key, else its making, as a page of a website with these tags. An answer which is stale is
    /// sent to everybody but the first who asks : that one makes it anew.
    #[must_use]
    pub fn look_up(self: &Arc<Self>, key: String, site: &str, tags: &[String]) -> Found {
        let now = Instant::now();
        let mut inner = self.inner.lock();
        let inner = &mut *inner;
        let mut before = None;
        if let Some((kept, used)) = inner.entries.get_mut(&key) {
            *used = now;
            let age = kept.age(now);
            if age == Age::Fresh || (age == Age::Stale && !inner.anew.insert(key.clone())) {
                return Found::Kept(Arc::clone(kept));
            }
            before = (age == Age::Stale).then(|| Arc::clone(kept));
        }
        inner.begun += 1;
        let number = inner.begun;
        inner.renders.insert(number, Render { site: site.to_owned(), tags: tags.to_vec(), is_dropped: false });
        Found::Making(Making { pages: Arc::clone(self), key, number, before })
    }

    /// Drops the answers of a website with one of these tags, also the ones which are being made.
    pub fn revalidate(&self, site: &str, tags: &[String]) -> usize {
        let mut inner = self.inner.lock();
        inner.drop_renders(|render| render.site == site && render.tags.iter().any(|tag| tags.contains(tag)));
        let mut dropped = 0;
        for tag in tags {
            let Some(keys) = inner.tags.remove(&(site.to_owned(), tag.clone())) else { continue };
            dropped += keys.iter().filter(|key| inner.remove(key)).count();
        }
        dropped
    }

    /// Drops every answer of a website.
    pub fn forget_site(&self, site: &str) {
        let mut inner = self.inner.lock();
        inner.drop_renders(|render| render.site == site);
        let keys: Vec<String> =
            inner.entries.iter().filter(|(_, (kept, _))| kept.site == site).map(|(key, _)| key.clone()).collect();
        for key in keys {
            inner.remove(&key);
        }
    }

    /// Drops every answer of every website.
    pub fn forget_all(&self) {
        let mut inner = self.inner.lock();
        inner.drop_renders(|_| true);
        inner.entries.clear();
        inner.tags.clear();
        inner.size = 0;
    }

    /// How many answers are kept, and their size.
    #[must_use]
    pub fn usage(&self) -> (usize, usize) {
        let inner = self.inner.lock();
        (inner.entries.len(), inner.size)
    }
}

/// The key an answer is kept under : the website and its version, where it is shown (`base` : the origin and the base
/// path), the path and the query (the names the page says, all of them by default), and for whom.
///
/// The order of the names of a query says nothing, the order of the values of one name does : a page reads them as a list.
#[must_use]
pub fn key_of(
    site: &str,
    version: i64,
    base: &str,
    path: &str,
    query: &str,
    names: Option<&[String]>,
    whom: &str,
) -> String {
    let mut pairs: Vec<(Cow<'_, str>, &str)> =
        query.split('&').filter(|pair| !pair.is_empty()).map(|pair| (name_of(pair), pair)).collect();
    if let Some(names) = names {
        pairs.retain(|(name, _)| names.iter().any(|kept| *kept == *name));
    }
    pairs.sort_by(|(first, _), (second, _)| first.cmp(second));
    let pairs: Vec<&str> = pairs.into_iter().map(|(_, pair)| pair).collect();
    format!("{site}|{version}|{base}|{path}?{}|{whom}", pairs.join("&"))
}

/// The name of a part of a query as a page reads it, however it is written (`p%61ge=2` is `page`).
fn name_of(pair: &str) -> Cow<'_, str> {
    let name = pair.split('=').next().unwrap_or_default();
    if name.contains('+') {
        let name = name.replace('+', " ");
        return Cow::Owned(percent_encoding::percent_decode_str(&name).decode_utf8_lossy().into_owned());
    }
    percent_encoding::percent_decode_str(name).decode_utf8_lossy()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kept(site: &str, tags: &[&str], body: &str) -> Kept {
        Kept {
            status: 200,
            headers: vec![("content-type".to_owned(), "text/html".to_owned())],
            body: bytes::Bytes::from(body.to_owned()),
            nonce: "n".to_owned(),
            at: Instant::now(),
            fresh: Duration::from_secs(60),
            stale: Duration::from_secs(30),
            tags: tags.iter().map(|tag| (*tag).to_owned()).collect(),
            site: site.to_owned(),
            for_anybody: false,
        }
    }

    /// The making of an answer nobody made yet.
    fn begin(pages: &Arc<Pages>, key: &str, site: &str, tags: &[&str]) -> Making {
        let tags: Vec<String> = tags.iter().map(|tag| (*tag).to_owned()).collect();
        match pages.look_up(key.to_owned(), site, &tags) {
            Found::Making(making) => making,
            Found::Kept(kept) => panic!("{key} is kept : {kept:?}"),
        }
    }

    fn make(pages: &Arc<Pages>, key: &str, answer: Kept) -> bool {
        let tags: Vec<&str> = answer.tags.iter().map(String::as_str).collect();
        begin(pages, key, &answer.site, &tags).keep(answer)
    }

    /// What is kept under a key. (Who only looks makes nothing.)
    fn get(pages: &Arc<Pages>, key: &str) -> Option<bytes::Bytes> {
        match pages.look_up(key.to_owned(), "none", &[]) {
            Found::Kept(kept) => Some(kept.body.clone()),
            Found::Making(_) => None,
        }
    }

    #[test]
    fn answers_are_kept_by_key_and_dropped_by_tag() {
        let pages = Arc::new(Pages::new(1 << 20));
        assert!(make(&pages, "a", kept("s1", &["products"], "A")));
        assert!(make(&pages, "b", kept("s1", &["orders", "products"], "B")));
        assert!(make(&pages, "c", kept("s2", &["products"], "C")));
        assert!(make(&pages, "d", kept("s1", &["orders"], "D")));
        assert_eq!(get(&pages, "a"), Some(bytes::Bytes::from("A")));
        assert_eq!(pages.revalidate("s1", &["products".to_owned()]), 2);
        assert!(get(&pages, "a").is_none() && get(&pages, "b").is_none());
        assert!(get(&pages, "c").is_some(), "the tag of another website");
        assert!(get(&pages, "d").is_some(), "another tag");
        assert_eq!(pages.inner.lock().tags.len(), 2, "a tag no answer has is not remembered");
        pages.forget_site("s1");
        assert!(get(&pages, "d").is_none());
        assert_eq!(pages.usage().0, 1);
        assert_eq!(pages.inner.lock().tags.len(), 1);
        pages.forget_all();
        assert_eq!(pages.usage(), (0, 0));
        let inner = pages.inner.lock();
        assert!(inner.tags.is_empty() && inner.renders.is_empty() && inner.anew.is_empty(), "{inner:?}");
    }

    #[test]
    fn an_answer_whose_tag_was_dropped_while_it_was_made_is_not_kept() {
        type Drops = fn(&Pages);
        let drops: [(&str, Drops, bool); 6] = [
            ("nothing", |_| {}, true),
            ("its tag", |pages| assert_eq!(pages.revalidate("s", &["other".to_owned(), "stock".to_owned()]), 0), false),
            ("another tag", |pages| assert_eq!(pages.revalidate("s", &["other".to_owned()]), 0), true),
            ("the tag of another website", |pages| assert_eq!(pages.revalidate("t", &["stock".to_owned()]), 0), true),
            ("its website", |pages| pages.forget_site("s"), false),
            ("everything", Pages::forget_all, false),
        ];
        for (what, drops, is_kept) in drops {
            let pages = Arc::new(Pages::new(1 << 20));
            let making = begin(&pages, "k", "s", &["stock"]);
            drops(&pages);
            // Who begins after it reads what is there now, whoever ends first.
            let later = begin(&pages, "k", "s", &["stock"]);
            assert!(later.keep(kept("s", &["stock"], "later")), "{what}");
            assert_eq!(making.keep(kept("s", &["stock"], "before")), is_kept, "{what}");
            let wanted = if is_kept { "before" } else { "later" };
            assert_eq!(get(&pages, "k"), Some(bytes::Bytes::from(wanted)), "{what}");
            assert!(pages.inner.lock().renders.is_empty(), "{what}");
        }
    }

    #[test]
    fn the_answers_used_longest_ago_make_room() {
        // Each answer takes 577 bytes here : five fit in 3,000, a sixth makes room.
        let pages = Arc::new(Pages::new(3_000));
        for name in ["one", "two"] {
            assert!(make(&pages, name, kept("s", &["all"], &"x".repeat(300))));
            std::thread::sleep(Duration::from_millis(2));
        }
        let _ = get(&pages, "one");
        std::thread::sleep(Duration::from_millis(2));
        for name in ["three", "four", "five"] {
            assert!(make(&pages, name, kept("s", &["all"], &"x".repeat(300))));
        }
        assert_eq!(pages.usage().0, 5);
        assert!(make(&pages, "six", kept("s", &["all"], &"x".repeat(300))));
        assert_eq!(pages.usage().0, 5);
        assert!(get(&pages, "two").is_none(), "used longest ago");
        assert!(get(&pages, "one").is_some());
        assert!(!make(&pages, "huge", kept("s", &["all"], &"h".repeat(1_000))));
        assert!(get(&pages, "huge").is_none(), "an answer larger than a quarter of the cache is not kept");
        // What went left nothing behind : a page asked with a query nobody asks again is one of very many.
        let keys = pages.inner.lock().tags[&("s".to_owned(), "all".to_owned())].len();
        assert_eq!(keys, 5);
    }

    #[test]
    fn an_answer_is_fresh_then_stale_then_old() {
        let mut answer = kept("s", &[], "x");
        let now = Instant::now();
        assert_eq!(answer.age(now), Age::Fresh);
        answer.at = now.checked_sub(Duration::from_secs(70)).unwrap_or(now);
        assert_eq!(answer.age(now), Age::Stale);
        answer.at = now.checked_sub(Duration::from_secs(100)).unwrap_or(now);
        assert_eq!(answer.age(now), Age::Old);
    }

    #[test]
    fn one_request_makes_a_stale_answer_anew_and_the_next_one_when_it_could_not() {
        let pages = Arc::new(Pages::new(1 << 20));
        let stale = |body: &str| Kept { fresh: Duration::ZERO, ..kept("s", &["stock"], body) };
        let anew = || begin(&pages, "k", "s", &["stock"]);
        assert!(make(&pages, "k", stale("one")));
        let making = anew();
        assert_eq!(making.before().map(|before| before.body.clone()), Some(bytes::Bytes::from("one")));
        assert_eq!(get(&pages, "k"), Some(bytes::Bytes::from("one")), "the others are sent the one of before");
        // It could not be made (its making ends, whatever ended it) : the next one tries.
        drop(making);
        let making = anew();
        assert_eq!(get(&pages, "k"), Some(bytes::Bytes::from("one")));
        assert!(making.keep(stale("two")));
        let making = anew();
        assert_eq!(get(&pages, "k"), Some(bytes::Bytes::from("two")));
        // It is no page which is kept any more : nobody is sent the one of before.
        making.leave_out();
        let making = anew();
        assert!(making.before().is_none());
        assert!(making.keep(kept("s", &["stock"], &"h".repeat(1 << 19))).eq(&false), "too large");
        assert_eq!(pages.usage(), (0, 0));
        assert!(pages.inner.lock().anew.is_empty() && pages.inner.lock().renders.is_empty());
    }

    #[test]
    fn the_key_holds_what_makes_another_answer() {
        let all = |query: &str| key_of("s", 3, "/ssr/shop", "/p", query, None, "anon");
        assert_eq!(all("b=2&a=1&utm=x"), "s|3|/ssr/shop|/p?a=1&b=2&utm=x|anon");
        assert_eq!(all("b=2&a=1"), all("a=1&b=2"));
        assert_ne!(all("a=1&a=2"), all("a=2&a=1"), "the values of a name are a list");
        assert_ne!(all("t%61g=b&tag=a"), all("tag=a&t%61g=b"), "however the name is written");
        let some = |query: &str| key_of("s", 3, "", "/p", query, Some(&["a".to_owned(), "a b".to_owned()]), "u:1");
        assert_eq!(some("b=2&a=1&utm=x"), "s|3||/p?a=1|u:1");
        for (query, kept) in [("%61=2", "%61=2"), ("a+b=2&c=1", "a+b=2"), ("a%20b=2", "a%20b=2"), ("%62=2", "")] {
            assert_eq!(some(query), format!("s|3||/p?{kept}|u:1"), "{query}");
        }
    }
}
