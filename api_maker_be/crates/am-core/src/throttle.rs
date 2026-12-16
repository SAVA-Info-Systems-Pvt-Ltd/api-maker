//! What is tried too often is refused for a while : the passwords of a sign in, the codes of its second step.
//!
//! A try is counted before it is looked at, by the Redis of the installation ([`crate::kv::incr`]) : every process
//! counts in the same place, and however many tries come in the same moment, no two are given the same number. What
//! the count says decides, so no more tries than the limit are ever looked at in a window. A window begins with its
//! first try and ends by itself : what is tried inside it does not make it longer.
//!
//! Without a Redis the process counts for itself ([`Local`]) : a sign in which needs no Redis (the captcha the root
//! user set for every sign in) is throttled all the same.

use std::time::{Duration, Instant};

use parking_lot::Mutex;

use crate::FastMap;
use crate::app::App;
use crate::request::ApiRequest;

/// A limit : how many tries a window takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Limit {
    /// What is counted, as its keys name it : `login-throttle:account`.
    pub(crate) name: &'static str,
    /// The tries a window takes.
    pub(crate) most: i64,
    /// How long a window lasts, from its first try, in seconds.
    pub(crate) window_seconds: u64,
}

impl Limit {
    /// The key the tries of `who` are counted under.
    pub(crate) fn key(&self, who: &str) -> String {
        format!("{}:{}:{who}", crate::kv::TEMP_INTERNAL, self.name)
    }

    /// Counts a try of `who`, and gives how many its window holds with this one.
    pub(crate) async fn count(&self, app: &App, who: &str) -> i64 {
        let key = self.key(who);
        match crate::kv::incr(app, &key, self.window_seconds).await {
            Some(count) => count,
            None => app.throttles.count(&key, Duration::from_secs(self.window_seconds)),
        }
    }

    /// Counts a try of `who`. Whether it is one too many : such a try is refused without being looked at.
    pub(crate) async fn is_over_with(&self, app: &App, who: &str) -> bool {
        self.count(app, who).await > self.most
    }

    /// Whether the window of `who` is full : a try now would be one too many. Nothing is counted.
    pub(crate) async fn is_full(&self, app: &App, who: &str) -> bool {
        let key = self.key(who);
        let shared = crate::kv::get(app, &key).await.and_then(|count| count.trim().parse::<i64>().ok()).unwrap_or(0);
        shared.max(app.throttles.counted(&key)) >= self.most
    }

    /// Forgets the tries of `who` : it proved who it is.
    pub(crate) async fn forget(&self, app: &App, who: &str) {
        let key = self.key(who);
        crate::kv::remove(app, &[&key]).await;
        app.throttles.forget(&key);
    }
}

/// The counts of a process which can not ask Redis : each with the moment its window ends.
#[derive(Debug, Default)]
pub struct Local {
    counts: Mutex<FastMap<String, (i64, Instant)>>,
}

impl Local {
    /// The most windows kept. Past them, the ones which are over go, and then the one which ends first : who fills
    /// the map to make a count forgotten spends that many tries on each of its own.
    const MOST: usize = 10_000;

    fn count(&self, key: &str, window: Duration) -> i64 {
        let now = Instant::now();
        let mut counts = self.counts.lock();
        if let Some((count, until)) = counts.get_mut(key)
            && *until > now
        {
            *count += 1;
            return *count;
        }
        if counts.len() >= Self::MOST {
            counts.retain(|_, (_, until)| *until > now);
        }
        if counts.len() >= Self::MOST
            && let Some(first) = counts.iter().min_by_key(|(_, (_, until))| *until).map(|(key, _)| key.clone())
        {
            counts.remove(&first);
        }
        counts.insert(key.to_owned(), (1, now + window));
        1
    }

    fn counted(&self, key: &str) -> i64 {
        let now = Instant::now();
        self.counts.lock().get(key).filter(|(_, until)| *until > now).map_or(0, |(count, _)| *count)
    }

    fn forget(&self, key: &str) {
        self.counts.lock().remove(key);
    }

    /// How many windows are kept.
    #[cfg(test)]
    fn len(&self) -> usize {
        self.counts.lock().len()
    }
}

/// The address a request came from, for what is counted by address : the other end of its connection. When that is
/// a program of this machine or of its private network, it is a proxy in front of the server, and the request came
/// from the address that proxy saw : the last one of `x-forwarded-for` which is no address of such a network (a
/// proxy adds the address it saw at the end; what stands before is what its caller said, and anyone can say
/// anything). A caller which reaches the server itself is never believed about its address.
///
/// An address is written one way, however it came (`::ffff:192.0.2.1` is `192.0.2.1`, `2001:DB8:0:0::1` is
/// `2001:db8::1`) : what is counted for it is counted in one place.
pub(crate) fn address_of(request: &ApiRequest) -> String {
    address_from(&request.remote_ip, request.header("x-forwarded-for"))
}

/// Whether an address is one of this machine or of a private network : where a proxy in front of the server is.
fn is_near(address: std::net::IpAddr) -> bool {
    match address.to_canonical() {
        std::net::IpAddr::V4(address) => address.is_loopback() || address.is_private() || address.is_link_local(),
        // `fc00::/7` (unique local addresses) and `fe80::/10` (link local).
        std::net::IpAddr::V6(address) => {
            address.is_loopback()
                || (address.segments()[0] & 0xfe00) == 0xfc00
                || (address.segments()[0] & 0xffc0) == 0xfe80
        }
    }
}

/// [`address_of`] for the other end of a connection and the `x-forwarded-for` of its request : the address of a web
/// socket.
pub(crate) fn address_from(remote: &str, forwarded: Option<&str>) -> String {
    let peer = remote.trim();
    let Ok(address) = peer.parse::<std::net::IpAddr>() else { return peer.to_owned() };
    let address = address.to_canonical();
    if is_near(address)
        && let Some(forwarded) = forwarded
    {
        let hops: Vec<std::net::IpAddr> = forwarded
            .split(',')
            .filter_map(|part| part.trim().parse::<std::net::IpAddr>().ok())
            .map(|address| address.to_canonical())
            .collect();
        if let Some(seen) = hops.iter().rev().find(|hop| !is_near(**hop)).or(hops.last()) {
            return seen.to_string();
        }
    }
    address.to_string()
}

#[cfg(test)]
mod tests {
    use bson::doc;

    use super::*;

    const LIMIT: Limit = Limit { name: "test-throttle", most: 3, window_seconds: 900 };

    #[test]
    fn a_window_counts_from_its_first_try_and_ends_by_itself() {
        let local = Local::default();
        let window = Duration::from_millis(40);
        assert_eq!(local.counted("a"), 0);
        assert_eq!((local.count("a", window), local.count("a", window), local.count("a", window)), (1, 2, 3));
        assert_eq!(local.counted("a"), 3);
        // Another key is counted apart.
        assert_eq!(local.count("b", window), 1);
        // The window ends when it said it would, whatever was counted in it : the next try begins a new one.
        std::thread::sleep(Duration::from_millis(60));
        assert_eq!(local.counted("a"), 0);
        assert_eq!(local.count("a", window), 1);
        // What is forgotten counts from one again.
        assert_eq!(local.count("a", Duration::from_secs(60)), 2);
        local.forget("a");
        assert_eq!((local.counted("a"), local.count("a", Duration::from_secs(60))), (0, 1));
    }

    #[test]
    fn the_counts_of_a_process_are_bounded() {
        let local = Local::default();
        // Windows which are over make room first.
        for at in 0..Local::MOST {
            local.count(&format!("over-{at}"), Duration::ZERO);
        }
        assert_eq!(local.len(), Local::MOST);
        assert_eq!(local.count("kept", Duration::from_secs(600)), 1);
        assert_eq!(local.len(), 1, "what was over is gone");
        // Then the window which ends first : the one which was counted long ago, not the one just counted.
        for (at, more) in (0..Local::MOST - 1).zip(0_u64..) {
            local.count(&format!("later-{at}"), Duration::from_secs(900 + more));
        }
        assert_eq!(local.len(), Local::MOST);
        assert_eq!(local.count("one more", Duration::from_secs(900)), 1);
        assert_eq!(local.len(), Local::MOST);
        assert_eq!(local.counted("kept"), 0, "the window which ends first made room");
        assert_eq!(local.counted("later-0"), 1);
    }

    #[tokio::test]
    async fn without_a_redis_the_process_counts_for_itself() {
        let (app, _root) = crate::testing::app().await;
        assert!(!LIMIT.is_full(&app, "ada").await);
        for expected in 1..=3 {
            assert_eq!(LIMIT.count(&app, "ada").await, expected);
        }
        assert!(LIMIT.is_full(&app, "ada").await, "three tries fill the window");
        assert!(LIMIT.is_over_with(&app, "ada").await, "the fourth is one too many");
        assert!(!LIMIT.is_full(&app, "grace").await, "another person has a window of its own");
        LIMIT.forget(&app, "ada").await;
        assert!(!LIMIT.is_full(&app, "ada").await);
        assert!(!LIMIT.is_over_with(&app, "ada").await);
        assert_eq!(LIMIT.key("ada"), "AM:temp:internal:test-throttle:ada");
    }

    /// The Redis of the installation counts : every try at the same moment gets a number of its own, so no more
    /// than the limit are let through, however many come together.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn tries_at_the_same_moment_are_each_counted_once() {
        let Some((app, _root)) = crate::testing::installation("throttle_counts").await else { return };
        let limit = Limit { name: "test-throttle-together", most: 10, window_seconds: 900 };
        // No other test flushes the counts of the shared Redis until they are read.
        let _keys_stay = crate::testing::INTERNAL_KEYS.write().await;
        limit.forget(&app, "ada").await;
        let tries: Vec<_> = (0..200)
            .map(|_| {
                let app = std::sync::Arc::clone(&app);
                tokio::spawn(async move { limit.count(&app, "ada").await })
            })
            .collect();
        let mut counted = Vec::new();
        for one in tries {
            counted.push(one.await.expect("counted"));
        }
        counted.sort_unstable();
        assert_eq!(counted, (1..=200).collect::<Vec<i64>>(), "every try has a number of its own");
        assert_eq!(counted.iter().filter(|count| **count <= limit.most).count(), 10, "ten are let through, no more");
        assert!(limit.is_full(&app, "ada").await);
        // The window got its end with its first try, and what was counted later did not move it.
        let left = redis_ttl(&app, &limit.key("ada")).await;
        assert!((1..=900).contains(&left), "{left}");
        limit.forget(&app, "ada").await;
        assert!(!limit.is_full(&app, "ada").await);
        crate::testing::drop_database(&app).await;
    }

    /// A count without an end (the process which began it died before it said when it ends) is given one by the
    /// next try.
    #[tokio::test]
    async fn a_count_which_was_left_without_an_end_gets_one() {
        let Some((app, _root)) = crate::testing::installation("throttle_ends").await else { return };
        let limit = Limit { name: "test-throttle-ends", most: 10, window_seconds: 60 };
        let key = limit.key("ada");
        // No other test flushes the counts of the shared Redis until they are read.
        let _keys_stay = crate::testing::INTERNAL_KEYS.write().await;
        assert!(crate::kv::set(&app, &key, "4", 0).await);
        assert_eq!(redis_ttl(&app, &key).await, -1);
        assert_eq!(limit.count(&app, "ada").await, 5);
        assert!((1..=60).contains(&redis_ttl(&app, &key).await));
        // A count which has its end keeps it : it is not given more time.
        let mut shorter = redis::cmd("EXPIRE");
        shorter.arg(&key).arg(5);
        let mut connection = app.events.connection().await.expect("a connection");
        let _: i64 = shorter.query_async(&mut connection).await.expect("set");
        assert_eq!(limit.count(&app, "ada").await, 6);
        assert!((1..=5).contains(&redis_ttl(&app, &key).await));
        // What is taken is there for one who asks only.
        assert!(crate::kv::set(&app, "AM:temp:internal:test-take", "once", 60).await);
        let takers: Vec<_> = (0..20)
            .map(|_| {
                let app = std::sync::Arc::clone(&app);
                tokio::spawn(async move { crate::kv::take(&app, "AM:temp:internal:test-take").await })
            })
            .collect();
        let mut taken = 0;
        for one in takers {
            taken += usize::from(one.await.expect("asked").as_deref() == Some("once"));
        }
        assert_eq!(taken, 1);
        assert_eq!(crate::kv::take(&app, "AM:temp:internal:test-take").await, None);
        limit.forget(&app, "ada").await;
        crate::testing::drop_database(&app).await;
    }

    async fn redis_ttl(app: &App, key: &str) -> i64 {
        let mut connection = app.events.connection().await.expect("a connection");
        let mut asked = redis::cmd("TTL");
        asked.arg(key);
        asked.query_async(&mut connection).await.expect("answered")
    }

    #[test]
    fn the_address_of_a_caller_is_the_one_nobody_can_make_up() {
        // A caller which reaches the server itself : its own address, whatever it says.
        assert_eq!(address_from("203.0.113.9", None), "203.0.113.9");
        assert_eq!(address_from("203.0.113.9", Some("10.0.0.1")), "203.0.113.9");
        assert_eq!(address_from("2001:db8::9", Some("198.51.100.1")), "2001:db8::9");
        // Behind a proxy of this machine or of its network : the address that proxy saw, the last one.
        assert_eq!(address_from("127.0.0.1", Some("198.51.100.1")), "198.51.100.1");
        assert_eq!(address_from("10.1.2.3", Some("1.2.3.4, 198.51.100.1")), "198.51.100.1");
        assert_eq!(address_from("::1", Some("made-up, 198.51.100.1 ")), "198.51.100.1");
        assert_eq!(
            address_from("192.168.1.1", Some("198.51.100.1, 10.0.0.7")),
            "198.51.100.1",
            "a second proxy of the network"
        );
        assert_eq!(address_from("172.16.0.1", Some("2001:db8::1")), "2001:db8::1");
        assert_eq!(address_from("fd00::1", Some("::ffff:198.51.100.1")), "198.51.100.1");
        // A proxy whose callers are all of the network, and one which says nothing.
        assert_eq!(address_from("127.0.0.1", Some("10.0.0.7, 10.0.0.8")), "10.0.0.8");
        assert_eq!(address_from("127.0.0.1", None), "127.0.0.1");
        assert_eq!(address_from("127.0.0.1", Some("nothing of it is an address")), "127.0.0.1");
        assert_eq!(address_from("127.0.0.1", Some("")), "127.0.0.1");
        // An address is written one way, however it came.
        assert_eq!(address_from("2001:0DB8:0000:0000:0000:0000:0000:0009", None), "2001:db8::9");
        assert_eq!(address_from("::1", Some("2001:0db8:0:0:0:0:0:9")), "2001:db8::9");
        assert_eq!(address_from("::ffff:203.0.113.9", Some("10.0.0.1")), "203.0.113.9");
        assert_eq!(address_from(" 203.0.113.9 ", None), "203.0.113.9");
        // What is no address is what it says.
        assert_eq!(address_from("", Some("203.0.113.9")), "");
        assert_eq!(address_from("a socket of this machine", None), "a socket of this machine");
    }
}
