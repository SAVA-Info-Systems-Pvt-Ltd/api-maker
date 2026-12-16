//! What the code of an account prints (`console.log`) : its console, which the admin panel shows.
//!
//! The Node.js backend reads the output of the containers of an account and appends it to one text in its
//! Redis (`DockerUtils.writeContainerLogsToRedis`). Here the runners hand over what the code printed
//! ([`am_sandbox::Output`]), and it goes to the same text : to the same place for who reads it.
//!
//! What is printed waits for a moment, so that many lines cost one write. A request whose code printed is
//! answered once its lines are written : who asks for the console right after an answer finds them.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock, Weak};
use std::time::Duration;

use parking_lot::Mutex;

use crate::app::App;

/// What waits at most this long before it is written (`logAppendFlushMS`).
const EVERY: Duration = Duration::from_millis(250);
/// The console of an account is emptied when it has this many characters, unless the settings say otherwise
/// (`maxCharsToStoreInConsoleLogsDefault`).
const MOST: u64 = 15_000_000;
/// A write to Redis never takes longer.
const PATIENCE: Duration = Duration::from_secs(5);

/// The key the console of an account is kept under (`getRedisKeyForUserLogs`).
#[must_use]
pub fn key(account: &str) -> String {
    format!("AM:temp:internal:{account}:logs")
}

/// What was printed and waits to be written, by account.
#[derive(Debug, Default)]
pub struct Console {
    waiting: Mutex<HashMap<String, String>>,
    /// The process which writes : known once it is there.
    app: OnceLock<Weak<App>>,
    /// A write of what waits is on its way.
    timed: AtomicBool,
    /// The characters which were written since the length of a console was looked at, by account.
    written: Mutex<HashMap<String, u64>>,
}

impl Console {
    /// Names the process which writes what waits.
    pub fn serve(&self, app: &Arc<App>) {
        let _ = self.app.set(Arc::downgrade(app));
    }

    /// Whether something of the account waits to be written.
    #[must_use]
    pub fn has_waiting(&self, account: &str) -> bool {
        self.waiting.lock().get(account).is_some_and(|text| !text.is_empty())
    }

    /// Writes what the code of an account printed so far.
    pub async fn flush(&self, app: &App, account: &str) {
        let Some(text) = self.waiting.lock().remove(account).filter(|text| !text.is_empty()) else { return };
        self.append(app, account, &text).await;
    }

    /// Writes what waits, of every account : also what was printed after its request was answered, which is written
    /// a moment later by itself. A request which waits for the work behind the answers (`x-am-wait-background-tasks`)
    /// finds the consoles written.
    pub async fn flush_all(&self, app: &App) {
        let waiting: Vec<(String, String)> = self.waiting.lock().drain().collect();
        for (account, text) in waiting {
            if !text.is_empty() {
                self.append(app, &account, &text).await;
            }
        }
    }

    /// Appends a text to the console of an account. A console which is full is emptied first : its length is
    /// looked at once as much was written as it may hold.
    async fn append(&self, app: &App, account: &str, text: &str) {
        let Some(mut connection) = app.events.connection().await else { return };
        let limit = app.settings.am.redis_internal.max_chars_to_store_in_console_logs.filter(|most| *most > 0);
        let limit = limit.unwrap_or(MOST);
        let key = key(account);
        let check = {
            let mut written = self.written.lock();
            let so_far = written.entry(account.to_owned()).or_default();
            *so_far += text.encode_utf16().count() as u64;
            let check = *so_far >= limit;
            if check {
                *so_far = 0;
            }
            check
        };
        let work = async {
            if check {
                let length: u64 = redis::cmd("STRLEN").arg(&key).query_async(&mut connection).await?;
                if length >= limit {
                    redis::cmd("DEL").arg(&key).query_async::<()>(&mut connection).await?;
                }
            }
            redis::cmd("APPEND").arg(&key).arg(text).query_async::<()>(&mut connection).await
        };
        match tokio::time::timeout(PATIENCE, work).await {
            Ok(Ok(())) => {}
            Ok(Err(error)) => tracing::warn!(%error, "what the code of an account printed could not be kept"),
            Err(_) => tracing::warn!("what the code of an account printed could not be kept in time"),
        }
    }
}

impl am_sandbox::Output for Console {
    fn printed(&self, account: &str, text: &str) {
        // What only a terminal understands is left out, as for every log.
        let text = crate::logs::sanitize(text);
        if text.is_empty() {
            return;
        }
        self.waiting.lock().entry(account.to_owned()).or_default().push_str(&text);
        // What nobody waits for (a line printed after its request was answered) is written a moment later.
        if self.timed.swap(true, Ordering::AcqRel) {
            return;
        }
        let Some(app) = self.app.get().and_then(Weak::upgrade) else {
            self.timed.store(false, Ordering::Release);
            return;
        };
        let Ok(runtime) = tokio::runtime::Handle::try_current() else {
            self.timed.store(false, Ordering::Release);
            return;
        };
        runtime.spawn(async move {
            tokio::time::sleep(EVERY).await;
            app.console.timed.store(false, Ordering::Release);
            app.console.flush_all(&app).await;
        });
    }
}

#[cfg(test)]
mod tests {
    use am_sandbox::Output;

    use super::*;

    #[test]
    fn what_is_printed_waits_under_its_account() {
        let console = Console::default();
        assert_eq!(key("608ea15e890e0c4d20101a4d"), "AM:temp:internal:608ea15e890e0c4d20101a4d:logs");
        assert!(!console.has_waiting("one"));
        console.printed("one", "a line\n");
        console.printed("one", "\u{1b}[31mred\u{1b}[39m\n");
        console.printed("two", "");
        assert!(console.has_waiting("one"));
        assert!(!console.has_waiting("two"));
        assert_eq!(console.waiting.lock().get("one").map(String::as_str), Some("a line\nred\n"));
    }
}
