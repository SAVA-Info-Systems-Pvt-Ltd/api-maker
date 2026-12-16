//! Where the entries of the logs go : the collection `am_logs` of the database of the logs, a batch at a time
//! (`LogWriteQueueUtils`).
//!
//! An entry which is finished waits in memory, and the ones which wait leave as one insert : when there are
//! [`BATCH`] of them, and [`EVERY`] after the first one arrived. Nothing reads the logs on a deadline, so a burst
//! of requests costs a few writes, not one each. A request which asks to wait for the work behind the answers
//! (`x-am-wait-background-tasks`) waits for the entries too.
//!
//! The logs never hold up the APIs and never take the server down : more than [`MOST`] waiting entries push out
//! the oldest ones, and a batch which can not be written is dropped.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use am_internal_db::Collection;
use bson::{Document, doc};

use crate::app::{App, collection};

/// The collection of the entries (`EAMModelNames.Logs`).
pub(crate) const ENTRIES: &str = "am_logs";
/// The entries of one insert, at most.
const BATCH: usize = 1000;
/// An entry waits this long, at most.
const EVERY: Duration = Duration::from_secs(5);
/// The entries which wait, at most.
const MOST: usize = 10_000;

/// The database the entries go to, as it was found last.
#[derive(Debug, Default)]
struct Found {
    /// The connection string it was made of.
    connection: Option<String>,
    database: Option<am_internal_db::Store>,
    entries: Option<Collection<Document>>,
}

/// Opens the store of the logs a URL names. A MongoDB URL kept encrypted with RSA is read as its plain value, its
/// password written the way a URL takes it (`MongooseUtils.connect`) ; an agent asks its server.
async fn open(app: &App, connection: &str) -> Result<am_internal_db::Store, am_internal_db::Error> {
    if connection == crate::data_store::OF_AN_AGENT {
        let Some(agent) = &app.agent else { return Err(am_internal_db::Error::store("no server to ask")) };
        return Ok(crate::data_store::of_an_agent(agent.backend(), true));
    }
    let plain = am_crypto::env::plain(connection);
    let url =
        if plain.trim_start().starts_with("mongodb") { crate::engine::mongo::encode_password(&plain) } else { plain };
    am_internal_db::Store::open(&url, &crate::data_store::options(&app.settings, true)).await
}

/// The task which writes the entries which wait a moment after the first one arrived ([`Store::take`]) : when it
/// ends by a panic, the store has no timer any more, and the next entry starts one.
struct Timed(Arc<App>);

impl Drop for Timed {
    fn drop(&mut self) {
        if std::thread::panicking() {
            self.0.logs.timed.store(false, Ordering::Release);
        }
    }
}

/// The entries which wait, and where they go.
#[derive(Debug, Default)]
pub struct Store {
    found: tokio::sync::Mutex<Found>,
    waiting: parking_lot::Mutex<Vec<Document>>,
    /// One insert at a time : entries which arrive meanwhile go with the next one.
    writing: tokio::sync::Mutex<()>,
    /// The task which writes what waits when its time is over is there.
    timed: AtomicBool,
    written: AtomicU64,
    dropped: AtomicU64,
    /// The connection string the root user set, decrypted, with the settings document it is from : decrypted
    /// once per document, not once per request. Read by every request : the requests never wait for each other.
    of_root: parking_lot::RwLock<Option<(std::sync::Weak<Document>, Option<String>)>>,
}

impl Store {
    /// The URL of the store of the logs : the one the root user set, else the one of the settings
    /// (`logs.dataStore`, `logs.mongo_db_connection_logs` : `connectToLogsDatabase`), else a file of its own next to
    /// an embedded store of the main data. `None` when the logs are off, or have no store. An agent asks its server
    /// ([`crate::data_store::OF_AN_AGENT`]).
    async fn connection(&self, app: &App) -> Option<String> {
        let logs = &app.settings.am.logs;
        if !logs.enable_logs {
            return None;
        }
        if app.agent.is_some() {
            return Some(crate::data_store::OF_AN_AGENT.to_owned());
        }
        let root = app.find_one(collection::ROOT_USER_SETTINGS, doc! { "active": true }).await.ok().flatten();
        let of_root = root.and_then(|root| self.of_root(app, &root));
        of_root
            .or_else(|| logs.store_url().map(str::to_owned))
            .or_else(|| crate::data_store::logs_next_to(app.meta.database()))
    }

    /// The connection string the root user set (`logDatabaseConnectionString`), when it set one.
    fn of_root(&self, app: &App, root: &Arc<Document>) -> Option<String> {
        // The very document : a weak reference keeps the memory of its document, so no other document is ever at
        // that address while it is kept.
        if let Some((owner, connection)) = self.of_root.read().as_ref()
            && std::ptr::eq(owner.as_ptr(), Arc::as_ptr(root))
        {
            return connection.clone();
        }
        let connection = root
            .get_str("logDatabaseConnectionString")
            .ok()
            .filter(|stored| !stored.is_empty())
            .and_then(|stored| am_crypto::fixed_iv::decrypt(stored, &app.settings.am.pass_db_encrypt_decrypt).ok())
            .filter(|connection| !connection.is_empty());
        *self.of_root.write() = Some((Arc::downgrade(root), connection.clone()));
        connection
    }

    /// Whether requests are logged at all : the logs are on and have a database. Asked by every request : the
    /// settings which name a database answer it without the settings of the root user.
    pub async fn is_wanted(&self, app: &App) -> bool {
        let logs = &app.settings.am.logs;
        if !logs.enable_logs {
            return false;
        }
        // The store of the root user, else the one of the settings (`connection`) : either one is a store.
        logs.store_url().is_some() || self.connection(app).await.is_some()
    }

    /// The collection of the entries. The database is looked for again when its connection string changed.
    async fn entries(&self, app: &App) -> Option<Collection<Document>> {
        self.found(app).await.1
    }

    /// Closes the store of the logs which was opened (an embedded file : its threads stop). The next entry opens it
    /// again.
    pub async fn close(&self) {
        let mut found = self.found.lock().await;
        found.entries = None;
        found.connection = None;
        if let Some(database) = found.database.take() {
            database.close().await;
        }
    }

    /// The database of the logs, when the logs have one (`connectionLogs`).
    pub(crate) async fn database(&self, app: &App) -> Option<am_internal_db::Store> {
        self.found(app).await.0
    }

    async fn found(&self, app: &App) -> (Option<am_internal_db::Store>, Option<Collection<Document>>) {
        let connection = self.connection(app).await;
        let mut found = self.found.lock().await;
        if found.connection != connection || (connection.is_some() && found.entries.is_none()) {
            if let Some(before) = found.database.take()
                && before.kind() == am_internal_db::Kind::Embedded
            {
                // The file of the logs which is left : closed, its threads stopped.
                tokio::spawn(async move { before.close().await });
            }
            found.database = match &connection {
                Some(connection) => match open(app, connection).await {
                    Ok(store) => Some(store),
                    Err(error) => {
                        tracing::warn!(%error, "the store of the logs can not be opened");
                        None
                    }
                },
                None => None,
            };
            found.entries = found.database.as_ref().map(|database| database.collection(ENTRIES));
            // A store of the logs which was just opened gets the indexes of its collections (its server makes them for
            // an agent).
            if let Some(database) = &found.database
                && app.agent.is_none()
            {
                crate::model_indexes::of_logs_database(database.clone());
            }
            found.connection = connection;
        }
        (found.database.clone(), found.entries.clone())
    }

    /// Takes an entry : it is written with the others which wait.
    pub fn take(&self, app: &Arc<App>, entry: Document) {
        let count = {
            let mut waiting = self.waiting.lock();
            if waiting.len() >= MOST {
                // The newest ones are the ones worth keeping when the database is behind.
                let over = waiting.len() - MOST + 1;
                waiting.drain(..over);
                self.dropped.fetch_add(over as u64, Ordering::Relaxed);
            }
            waiting.push(entry);
            waiting.len()
        };
        if count >= BATCH {
            let app = Arc::clone(app);
            tokio::spawn(async move { app.logs.write_batch(&app).await });
        }
        if !self.timed.swap(true, Ordering::AcqRel) {
            let app = Arc::clone(app);
            tokio::spawn(async move {
                // A timer which panics is no timer any more : the next entry starts one. Without this the entries
                // would wait until a whole batch of them is there.
                let _timed = Timed(Arc::clone(&app));
                loop {
                    tokio::time::sleep(EVERY).await;
                    app.logs.write_batch(&app).await;
                    if app.logs.waiting.lock().is_empty() {
                        app.logs.timed.store(false, Ordering::Release);
                        // An entry which arrived in between has no task of its own.
                        if app.logs.waiting.lock().is_empty() || app.logs.timed.swap(true, Ordering::AcqRel) {
                            return;
                        }
                    }
                }
            });
        }
    }

    /// Writes one batch of the entries which wait.
    async fn write_batch(&self, app: &App) {
        let _one_at_a_time = self.writing.lock().await;
        let batch: Vec<Document> = {
            let mut waiting = self.waiting.lock();
            let count = waiting.len().min(BATCH);
            waiting.drain(..count).collect()
        };
        if batch.is_empty() {
            return;
        }
        let count = batch.len() as u64;
        let Some(entries) = self.entries(app).await else {
            self.dropped.fetch_add(count, Ordering::Relaxed);
            return;
        };
        // One entry which is refused does not take the others with it.
        match entries.insert_many(batch).ordered(false).await {
            Ok(_) => {
                self.written.fetch_add(count, Ordering::Relaxed);
            }
            Err(error) => {
                self.dropped.fetch_add(count, Ordering::Relaxed);
                tracing::warn!(%error, count, "entries of the logs could not be written");
            }
        }
    }

    /// Writes every entry which waits (`flushNow`) : for a request which waits for the work behind the
    /// answers, and when the process ends.
    pub async fn write_all(&self, app: &App) {
        while !self.waiting.lock().is_empty() {
            self.write_batch(app).await;
        }
        // An insert which was on its way is over when this returns.
        drop(self.writing.lock().await);
    }

    /// How many entries were written, and how many were dropped.
    #[must_use]
    pub fn counts(&self) -> (u64, u64) {
        (self.written.load(Ordering::Relaxed), self.dropped.load(Ordering::Relaxed))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_timer_which_panics_leaves_no_timer_behind() {
        let (app, _root) = crate::testing::app().await;
        // The task which writes a moment after the first entry is there, and panics : the store has no timer any
        // more, so the next entry starts one.
        app.logs.timed.store(true, Ordering::Release);
        let timed = Timed(Arc::clone(&app));
        let timer = tokio::spawn(async move {
            let _timed = timed;
            panic!("on purpose");
        });
        assert!(timer.await.is_err());
        assert!(!app.logs.timed.load(Ordering::Acquire));
        // A timer which ends as it should says so itself : the value changes nothing then.
        app.logs.timed.store(true, Ordering::Release);
        drop(Timed(Arc::clone(&app)));
        assert!(app.logs.timed.load(Ordering::Acquire));
    }
}
