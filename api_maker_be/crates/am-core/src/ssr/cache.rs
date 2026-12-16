//! The answers of pages which say they are kept (`config.cache`), in the memory of this process.
//!
//! An answer is kept as it was rendered : its markers are written for each request (the CSRF token of the visitor
//! differs), with the nonce it was kept with (its page and its CSP have to agree). It is kept for everyone
//! (`scope: 'public'`, anonymous visitors only), or for one visitor (`scope: 'user'`), under the version of its
//! website : a save of the website makes every kept answer of it stale at once. `ctx.revalidate('products')` drops
//! the answers of the pages with that tag.
//!
//! What is kept has a size in all (`ssr.cacheMb`) : past it, the answers used longest ago go.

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
    /// The keys whose answers are being made anew : one request makes it, the others are sent the stale one.
    making: HashSet<String>,
}

impl Pages {
    /// A cache of this many bytes.
    #[must_use]
    pub fn new(budget: usize) -> Self {
        Self { inner: Mutex::new(Inner::default()), budget }
    }

    /// The answer kept under a key.
    #[must_use]
    pub fn get(&self, key: &str) -> Option<Arc<Kept>> {
        let mut inner = self.inner.lock();
        let entry = inner.entries.get_mut(key)?;
        entry.1 = Instant::now();
        Some(Arc::clone(&entry.0))
    }

    /// Whether this request makes the stale answer of a key anew : the first which asks does.
    #[must_use]
    pub fn begin_remaking(&self, key: &str) -> bool {
        self.inner.lock().making.insert(key.to_owned())
    }

    /// Keeps an answer under a key.
    pub fn put(&self, key: String, kept: Kept) {
        let size = kept.size();
        if size > self.budget / 4 {
            self.inner.lock().making.remove(&key);
            return;
        }
        let kept = Arc::new(kept);
        let mut inner = self.inner.lock();
        inner.making.remove(&key);
        for tag in &kept.tags {
            inner.tags.entry((kept.site.clone(), tag.clone())).or_default().insert(key.clone());
        }
        if let Some((old, _)) = inner.entries.insert(key, (kept, Instant::now())) {
            inner.size = inner.size.saturating_sub(old.size());
        }
        inner.size += size;
        while inner.size > self.budget {
            let Some(oldest) = inner.entries.iter().min_by_key(|(_, (_, used))| *used).map(|(key, _)| key.clone())
            else {
                break;
            };
            if let Some((old, _)) = inner.entries.remove(&oldest) {
                inner.size = inner.size.saturating_sub(old.size());
            }
        }
    }

    /// Drops the answers of a website with one of these tags.
    pub fn revalidate(&self, site: &str, tags: &[String]) -> usize {
        let mut inner = self.inner.lock();
        let mut dropped = 0;
        for tag in tags {
            let Some(keys) = inner.tags.remove(&(site.to_owned(), tag.clone())) else { continue };
            for key in keys {
                if let Some((old, _)) = inner.entries.remove(&key) {
                    inner.size = inner.size.saturating_sub(old.size());
                    dropped += 1;
                }
            }
        }
        dropped
    }

    /// Drops every answer of a website.
    pub fn forget_site(&self, site: &str) {
        let mut inner = self.inner.lock();
        let keys: Vec<String> =
            inner.entries.iter().filter(|(_, (kept, _))| kept.site == site).map(|(key, _)| key.clone()).collect();
        for key in keys {
            if let Some((old, _)) = inner.entries.remove(&key) {
                inner.size = inner.size.saturating_sub(old.size());
            }
        }
        inner.tags.retain(|(of, _), _| of != site);
    }

    /// How many answers are kept, and their size.
    #[must_use]
    pub fn usage(&self) -> (usize, usize) {
        let inner = self.inner.lock();
        (inner.entries.len(), inner.size)
    }
}

/// The key an answer is kept under : the website and its version, where it is shown (`base` : the origin and the base
/// path), the path and the query (the names the page says, all of them by default, in their order), and for whom.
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
    let mut pairs: Vec<&str> = query.split('&').filter(|pair| !pair.is_empty()).collect();
    if let Some(names) = names {
        pairs.retain(|pair| {
            let name = pair.split('=').next().unwrap_or_default();
            names.iter().any(|kept| kept == name)
        });
    }
    pairs.sort_unstable();
    format!("{site}|{version}|{base}|{path}?{}|{whom}", pairs.join("&"))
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
        }
    }

    #[test]
    fn answers_are_kept_by_key_and_dropped_by_tag() {
        let pages = Pages::new(1 << 20);
        pages.put("a".to_owned(), kept("s1", &["products"], "A"));
        pages.put("b".to_owned(), kept("s1", &["orders"], "B"));
        pages.put("c".to_owned(), kept("s2", &["products"], "C"));
        assert_eq!(pages.get("a").map(|kept| kept.body.clone()), Some(bytes::Bytes::from("A")));
        assert_eq!(pages.revalidate("s1", &["products".to_owned()]), 1);
        assert!(pages.get("a").is_none());
        assert!(pages.get("c").is_some(), "the tag of another website");
        pages.forget_site("s1");
        assert!(pages.get("b").is_none());
        assert_eq!(pages.usage().0, 1);
    }

    #[test]
    fn the_answers_used_longest_ago_make_room() {
        // Each answer takes 577 bytes here : five fit in 3,000, a sixth makes room.
        let pages = Pages::new(3_000);
        for name in ["one", "two"] {
            pages.put(name.to_owned(), kept("s", &[], &"x".repeat(300)));
            std::thread::sleep(Duration::from_millis(2));
        }
        let _ = pages.get("one");
        std::thread::sleep(Duration::from_millis(2));
        for name in ["three", "four", "five"] {
            pages.put(name.to_owned(), kept("s", &[], &"x".repeat(300)));
        }
        assert_eq!(pages.usage().0, 5);
        pages.put("six".to_owned(), kept("s", &[], &"x".repeat(300)));
        assert_eq!(pages.usage().0, 5);
        assert!(pages.get("two").is_none(), "used longest ago");
        assert!(pages.get("one").is_some());
        pages.put("huge".to_owned(), kept("s", &[], &"h".repeat(1_000)));
        assert!(pages.get("huge").is_none(), "an answer larger than a quarter of the cache is not kept");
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
        let pages = Pages::new(1 << 20);
        assert!(pages.begin_remaking("k"));
        assert!(!pages.begin_remaking("k"), "one request makes it anew");
    }

    #[test]
    fn the_key_holds_what_makes_another_answer() {
        assert_eq!(
            key_of("s", 3, "/ssr/shop", "/p", "b=2&a=1&utm=x", None, "anon"),
            "s|3|/ssr/shop|/p?a=1&b=2&utm=x|anon"
        );
        assert_eq!(key_of("s", 3, "", "/p", "b=2&a=1&utm=x", Some(&["a".to_owned()]), "u:1"), "s|3||/p?a=1|u:1");
    }
}
