//! The embedded store : a SQLite file inside the process.
//!
//! - **SQLite calls run on threads of their own**, never on the threads of the runtime : one thread with the writing
//!   connection, a few with reading ones. Their stacks are large ([`STACK`]) : `am-docdb` goes down deep documents
//!   and expressions by recursion.
//! - **One writer at a time.** A write outside a transaction takes the gate of the writer for the time of its job, in
//!   one SQLite transaction (`BEGIN IMMEDIATE … COMMIT`). A transaction takes the gate from its begin to its end : the
//!   writes of other tasks wait for it, at most [`GATE_WAIT`], then fail with a conflict which passes.
//! - **Reads outside a transaction never wait** : each runs on a reading connection, in one snapshot of the WAL.
//! - **An error in a transaction ends it**, as in MongoDB : nothing of it is stored, and what follows is refused
//!   (`NoSuchTransaction`). A transaction open longer than its limit (10 minutes) is ended the same way.
//! - **Expired documents** (TTL indexes) are removed every 60 s, 1,000 at a time, as MongoDB's TTL monitor does.
//! - `sqlite::memory:` is a temporary file, removed when its last connection closes : the same connections and the
//!   same snapshots as a file.
//! - **The format of the file** ([`FORMAT`]) : a newer one is refused, an older one is upgraded at the opening, after
//!   a copy of the file next to it.

mod engine;
pub(crate) mod schema;
pub(crate) mod tools;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::RecvTimeoutError;
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use bson::{Bson, Document};
use rusqlite::types::Value;
use rusqlite::{Connection, OpenFlags, TransactionBehavior};

use self::engine::Conn;
pub use self::schema::FORMAT;
use self::schema::sql_error;
pub use self::tools::{Backup, Checked, file_format, hash_file};
use crate::cursor::{Cursor, NextBatch};
use crate::error::TRANSIENT_TRANSACTION_ERROR;
use crate::operation::{Operation, Reply};
use crate::transaction::{State, Transaction};
use crate::url::SqliteLocation;
use crate::{Error, Result, StoreOptions};

/// How long a write waits for the transaction of another task to end before it fails with a conflict which passes.
pub const GATE_WAIT: Duration = Duration::from_secs(60);

/// The stack of the threads of a store.
pub const STACK: usize = 32 * 1024 * 1024;

/// How often expired documents are removed.
const TTL_PERIOD: Duration = Duration::from_secs(60);

/// How long a thread of the store has nothing to do before it gives back the memory of its connection (the pages of
/// its cache, its prepared statements), unless the options say otherwise. A reader which is not the last one ends then.
const IDLE: Duration = Duration::from_secs(30);

/// How many expired documents one pass removes, before the writer is given to others.
const TTL_BATCH: usize = 1_000;

type Job = Box<dyn FnOnce(&mut Conn) + Send>;

enum Message {
    Run(Job),
    Stop,
}

/// Where work is sent : the queue of the writer, or the readers.
trait Queue {
    fn send_job(&self, job: Job) -> Result<()>;
}

impl Queue for mpsc::Sender<Message> {
    fn send_job(&self, job: Job) -> Result<()> {
        self.send(Message::Run(job)).map_err(|_| closed())
    }
}

impl Queue for Readers {
    fn send_job(&self, job: Job) -> Result<()> {
        self.send(job)
    }
}

/// The readers of a store, which share one queue : one at least, one more each time more reads wait than readers do
/// (up to `most`, `storeOptions.readers`), each with a connection of its own. A reader which had nothing to read
/// for [`IDLE`] ends, but the last one, which gives back the memory of its connection : an idle store keeps one
/// reader, its cache empty, and a busy one as many as its reads need.
///
/// A reader counts once it connected (`alive`), and a reader ends only while another one is alive : a read never waits
/// for readers which are all gone, even when a new one can not connect.
struct Readers {
    queue: mpsc::Sender<Message>,
    state: Arc<ReaderState>,
}

/// What the readers of a store share.
struct ReaderState {
    messages: parking_lot::Mutex<mpsc::Receiver<Message>>,
    most: usize,
    /// The readers which run, connected.
    alive: AtomicUsize,
    /// The readers which start : they connect.
    starting: AtomicUsize,
    /// The readers which wait for a read.
    waiting: AtomicUsize,
    /// The reads sent which no reader took yet.
    queued: AtomicUsize,
    /// The threads of the readers, and whether the store stopped them : no reader starts after.
    threads: parking_lot::Mutex<(Vec<std::thread::JoinHandle<()>>, bool)>,
    /// The readers started, which names their threads.
    started: AtomicUsize,
    /// How long a reader has nothing to read before it rests, or ends.
    idle: Duration,
    opening: Opening,
}

/// What a new reader opens its connection with.
struct Opening {
    path: PathBuf,
    options: StoreOptions,
    temporary: bool,
    database: String,
    catalog: engine::SharedCatalog,
    files: Option<Arc<TemporaryFiles>>,
}

impl Readers {
    /// The readers of a store : the first one reads on `first`, the connection the opening of the store made.
    fn start(first: Connection, most: usize, opening: Opening) -> Result<Self> {
        let (queue, messages) = mpsc::channel::<Message>();
        let state = Arc::new(ReaderState {
            messages: parking_lot::Mutex::new(messages),
            most: most.max(1),
            alive: AtomicUsize::new(1),
            starting: AtomicUsize::new(0),
            waiting: AtomicUsize::new(0),
            queued: AtomicUsize::new(0),
            threads: parking_lot::Mutex::new((Vec::new(), false)),
            started: AtomicUsize::new(0),
            idle: opening.options.idle.unwrap_or(IDLE),
            opening,
        });
        let conn = Conn::new(first, state.opening.database.clone(), Arc::clone(&state.opening.catalog), true);
        let thread = spawn_reader(&state, conn)?;
        state.threads.lock().0.push(thread);
        Ok(Self { queue, state })
    }

    /// Sends a read to the readers : one more starts when more reads wait than readers do.
    fn send(&self, job: Job) -> Result<()> {
        let state = &self.state;
        state.queued.fetch_add(1, Ordering::AcqRel);
        if self.queue.send(Message::Run(job)).is_err() {
            state.queued.fetch_sub(1, Ordering::AcqRel);
            return Err(closed());
        }
        if state.queued.load(Ordering::Acquire) > state.waiting.load(Ordering::Acquire) {
            grow(state);
        }
        Ok(())
    }

    /// Stops every reader (none starts any more) : their threads, to wait for.
    fn stop(&self) -> Vec<std::thread::JoinHandle<()>> {
        let mut threads = self.state.threads.lock();
        threads.1 = true;
        // One stop for each reader there can be : a reader takes one and ends.
        for _ in 0..self.state.most {
            let _ = self.queue.send(Message::Stop);
        }
        std::mem::take(&mut threads.0)
    }

    /// The readers which run.
    #[cfg(test)]
    fn alive(&self) -> usize {
        self.state.alive.load(Ordering::Acquire)
    }
}

/// One more reader, when there is room for it and the store runs : it opens its connection on its own thread.
fn grow(state: &Arc<ReaderState>) {
    let mut threads = state.threads.lock();
    if threads.1 || state.alive.load(Ordering::Acquire) + state.starting.load(Ordering::Acquire) >= state.most {
        return;
    }
    state.starting.fetch_add(1, Ordering::AcqRel);
    // The threads of the readers which ended go.
    threads.0.retain(|thread| !thread.is_finished());
    let opening = Arc::clone(state);
    let at = state.started.fetch_add(1, Ordering::AcqRel) + 1;
    let started =
        std::thread::Builder::new().name(format!("am-store-reader-{at}")).stack_size(STACK).spawn(move || {
            let options = &opening.opening;
            match connect(&options.path, &options.options, Role::Reader, options.temporary) {
                Ok(connection) => {
                    let conn = Conn::new(connection, options.database.clone(), Arc::clone(&options.catalog), true);
                    // Counted alive before it is counted out of the starting ones : never one reader too few.
                    opening.alive.fetch_add(1, Ordering::AcqRel);
                    opening.starting.fetch_sub(1, Ordering::AcqRel);
                    read_until_stopped(&opening, conn);
                }
                Err(error) => {
                    opening.starting.fetch_sub(1, Ordering::AcqRel);
                    tracing::warn!(%error, "a reader of the store could not connect : the others read");
                }
            }
        });
    match started {
        Ok(thread) => threads.0.push(thread),
        Err(error) => {
            state.starting.fetch_sub(1, Ordering::AcqRel);
            tracing::warn!(%error, "a reader of the store could not start : the others read");
        }
    }
}

/// The thread of a reader.
fn spawn_reader(state: &Arc<ReaderState>, conn: Conn) -> Result<std::thread::JoinHandle<()>> {
    let state = Arc::clone(state);
    std::thread::Builder::new()
        .name("am-store-reader-0".to_owned())
        .stack_size(STACK)
        .spawn(move || read_until_stopped(&state, conn))
        .map_err(|error| Error::store(format!("a thread of the store could not start : {error}")))
}

/// A reader : the reads of the shared queue, until the store stops, or until it had nothing to read for [`IDLE`] and
/// is not the last reader.
fn read_until_stopped(state: &ReaderState, mut conn: Conn) {
    let files = state.opening.files.clone();
    let mut rested = false;
    loop {
        state.waiting.fetch_add(1, Ordering::AcqRel);
        let message = state.messages.lock().recv_timeout(state.idle);
        state.waiting.fetch_sub(1, Ordering::AcqRel);
        match message {
            Ok(Message::Run(job)) => {
                state.queued.fetch_sub(1, Ordering::AcqRel);
                job(&mut conn);
                rested = false;
            }
            Ok(Message::Stop) | Err(RecvTimeoutError::Disconnected) => break,
            Err(RecvTimeoutError::Timeout) => {
                if leave(&state.alive) {
                    drop(conn);
                    drop(files);
                    return;
                }
                if !rested {
                    rest(&mut conn);
                    rested = true;
                }
            }
        }
    }
    state.alive.fetch_sub(1, Ordering::AcqRel);
    drop(conn);
    drop(files);
}

/// Whether a reader which had nothing to do may end : it is not the last one (it is counted out then).
fn leave(alive: &AtomicUsize) -> bool {
    let mut now = alive.load(Ordering::Acquire);
    while now > 1 {
        match alive.compare_exchange(now, now - 1, Ordering::AcqRel, Ordering::Acquire) {
            Ok(_) => return true,
            Err(seen) => now = seen,
        }
    }
    false
}

/// What a connection with nothing to do gives back : the pages of its cache and its prepared statements (it reads
/// and prepares them again when it works again), and what the allocators hold free for its thread.
fn rest(conn: &mut Conn) {
    release_memory(&conn.sql);
    conn.sql.flush_prepared_statement_cache();
    am_memory::collect_this_thread();
    am_memory::give_back_c();
}

/// Gives back the pages of the cache of a connection which nothing holds (`sqlite3_db_release_memory`) : the connection
/// reads them again from the file, or the cache of the system.
fn release_memory(connection: &Connection) {
    let _ = connection.release_memory();
}

/// The files of a temporary store (`sqlite::memory:`), removed when the last of their connections closes.
struct TemporaryFiles(PathBuf);

impl Drop for TemporaryFiles {
    fn drop(&mut self) {
        remove_files(&self.0);
    }
}

/// Removes the file of a store and the files SQLite keeps beside it.
fn remove_files(path: &Path) {
    for suffix in ["", "-wal", "-shm", "-journal"] {
        let mut name = path.as_os_str().to_owned();
        name.push(suffix);
        let _ = std::fs::remove_file(PathBuf::from(name));
    }
}

/// What a store shares with its threads, its cursors and its transactions.
struct Shared {
    database: String,
    path: PathBuf,
    temporary: bool,
    writer: mpsc::Sender<Message>,
    readers: Readers,
    gate: Arc<tokio::sync::Mutex<()>>,
    closed: AtomicBool,
    stop: tokio::sync::watch::Sender<bool>,
    threads: parking_lot::Mutex<Vec<std::thread::JoinHandle<()>>>,
    ttl_period: Duration,
    longest: Duration,
    _files: Option<Arc<TemporaryFiles>>,
}

impl Drop for Shared {
    fn drop(&mut self) {
        // A temporary store ends with its last handle, and its files with it. Its threads close their connections after
        // this, and a process which ends meanwhile would leave the files. (Windows removes no file which is open : they go
        // with the last connection there.)
        if self.temporary {
            remove_files(&self.path);
        }
    }
}

/// The embedded store.
#[derive(Clone)]
pub(crate) struct SqliteBackend {
    shared: Arc<Shared>,
}

fn closed() -> Error {
    Error::store("the store is closed")
}

fn aborted() -> Error {
    Error::command(251, "NoSuchTransaction", "Transaction has been aborted : an operation of it failed.")
}

fn panic_text(panic: &(dyn std::any::Any + Send)) -> String {
    panic
        .downcast_ref::<&str>()
        .map(|text| (*text).to_owned())
        .or_else(|| panic.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "a panic".to_owned())
}

/// Runs work on the thread of a queue and gives its result. A panic of the work is an error : the thread lives on, and
/// what the work left open is undone (unless a transaction holds the connection : its owner ends it).
async fn on_thread<T: Send + 'static>(
    queue: &impl Queue,
    work: impl FnOnce(&mut Conn) -> Result<T> + Send + 'static,
) -> Result<T> {
    let (answer, answered) = tokio::sync::oneshot::channel();
    let job: Job = Box::new(move |conn| {
        let result =
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| work(&mut *conn))).unwrap_or_else(|panic| {
                if conn.lease.is_none() && !conn.sql.is_autocommit() {
                    let _ = conn.sql.execute_batch("ROLLBACK");
                }
                conn.forget_catalog();
                Err(Error::store(format!("the store failed : {}", panic_text(panic.as_ref()))))
            });
        let _ = answer.send(result);
    });
    queue.send_job(job)?;
    answered.await.map_err(|_| closed())?
}

/// Runs a statement to its end, whatever rows it gives (`PRAGMA`s).
fn run_pragma(connection: &Connection, sql: &str) -> Result<()> {
    let mut statement = connection.prepare(sql).map_err(sql_error)?;
    let mut rows = statement.raw_query();
    while rows.next().map_err(sql_error)?.is_some() {}
    Ok(())
}

/// A write outside a transaction : one SQLite transaction. What the work wrote before an error stays, as with MongoDB
/// (the documents of an `insert_many` before the refused one).
fn in_write<T>(conn: &mut Conn, work: impl FnOnce(&mut Conn) -> Result<T>) -> Result<T> {
    if !conn.sql.is_autocommit() {
        // Never expected : a transaction left open would take this write in.
        tracing::error!("the writing connection of the store was left in a transaction : it is rolled back");
        let _ = conn.sql.execute_batch("ROLLBACK");
        conn.lease = None;
        conn.forget_catalog();
    }
    conn.sql.execute_batch("BEGIN IMMEDIATE").map_err(sql_error)?;
    let result = work(conn);
    if conn.sql.is_autocommit() {
        // SQLite ended the transaction itself (a full disk…).
        conn.forget_catalog();
        return result;
    }
    if let Err(error) = conn.sql.execute_batch("COMMIT") {
        let _ = conn.sql.execute_batch("ROLLBACK");
        conn.forget_catalog();
        return Err(sql_error(error));
    }
    result
}

/// Work which SQLite stops at a deadline (`max_time`) : `sqlite3_interrupt` through the progress handler.
fn with_deadline<T>(
    conn: &mut Conn,
    deadline: Option<Instant>,
    work: impl FnOnce(&mut Conn) -> Result<T>,
) -> Result<T> {
    let Some(at) = deadline else { return work(conn) };
    conn.sql.progress_handler(10_000, Some(move || Instant::now() > at)).map_err(sql_error)?;
    let result = work(conn);
    let _ = conn.sql.progress_handler(0, None::<fn() -> bool>);
    result
}

/// A read outside a transaction : one snapshot of the WAL.
fn in_snapshot<T>(conn: &mut Conn, deadline: Option<Instant>, work: impl FnOnce(&mut Conn) -> Result<T>) -> Result<T> {
    conn.sql.execute_batch("BEGIN").map_err(sql_error)?;
    let result = with_deadline(conn, deadline, work);
    if !conn.sql.is_autocommit() {
        let _ = conn.sql.execute_batch("COMMIT");
    }
    result
}

/// When a read gives up : its `max_time` from now.
fn deadline_of(operation: &Operation) -> Option<Instant> {
    let max_time = match operation {
        Operation::Find { spec, .. } => spec.max_time,
        Operation::Aggregate { max_time, .. } | Operation::Count { max_time, .. } => *max_time,
        _ => None,
    };
    max_time.map(|duration| Instant::now() + duration)
}

/// The lease of the transaction, when the transaction is one of an embedded store.
fn lease_of(transaction: Option<&Transaction>) -> Option<&Lease> {
    match transaction.map(Transaction::state) {
        Some(State::Sqlite(lease)) => Some(lease),
        _ => None,
    }
}

impl Shared {
    /// Waits for the gate of the writer.
    async fn gate(&self) -> Result<tokio::sync::OwnedMutexGuard<()>> {
        tokio::time::timeout(GATE_WAIT, Arc::clone(&self.gate).lock_owned()).await.map_err(|_| {
            Error::transient(format!(
                "the store is busy : a transaction has held its writer for more than {} s",
                GATE_WAIT.as_secs()
            ))
        })
    }

    fn check_open(&self) -> Result<()> {
        if self.closed.load(Ordering::Acquire) { Err(closed()) } else { Ok(()) }
    }

    /// Runs an operation outside a transaction.
    async fn execute(&self, operation: Operation) -> Result<Reply> {
        self.check_open()?;
        if operation.writes() {
            let _gate = self.gate().await?;
            return on_thread(&self.writer, move |conn| in_write(conn, |conn| engine::write(conn, &operation))).await;
        }
        let deadline = deadline_of(&operation);
        let info = matches!(operation, Operation::Info);
        let reply =
            on_thread(&self.readers, move |conn| in_snapshot(conn, deadline, |conn| engine::read(conn, &operation)))
                .await?;
        Ok(if info { self.with_file(reply) } else { reply })
    }

    /// The information of the store, with its file.
    fn with_file(&self, reply: Reply) -> Reply {
        match reply {
            Reply::One(Some(mut info)) => {
                let file = if self.temporary { Bson::Null } else { Bson::String(self.path.display().to_string()) };
                info.insert("file", file);
                Reply::One(Some(info))
            }
            other => other,
        }
    }

    /// Removes the expired documents, a batch at a time : how many.
    async fn expire(&self) -> Result<u64> {
        let mut total = 0_u64;
        loop {
            self.check_open()?;
            let gate = self.gate().await?;
            let now = bson::DateTime::now();
            let deleted =
                on_thread(&self.writer, move |conn| in_write(conn, |conn| engine::expire(conn, now, TTL_BATCH)))
                    .await?;
            drop(gate);
            total += u64::try_from(deleted).unwrap_or(0);
            if deleted < TTL_BATCH {
                break;
            }
            tokio::task::yield_now().await;
        }
        if total > 0 {
            // The pages of the removed documents go back to the disk (`auto_vacuum=INCREMENTAL`).
            let _gate = self.gate().await?;
            on_thread(&self.writer, |conn| run_pragma(&conn.sql, "PRAGMA incremental_vacuum(4096)")).await?;
        }
        Ok(total)
    }
}

impl SqliteBackend {
    /// Opens (or makes) an embedded store.
    pub(crate) async fn open(location: SqliteLocation, options: &StoreOptions) -> Result<Self> {
        let options = options.clone();
        tokio::task::spawn_blocking(move || open_blocking(location, &options))
            .await
            .map_err(|error| Error::store(format!("the store could not be opened : {error}")))?
    }

    /// The name of the database (in the text of a duplicate key).
    pub(crate) fn database_name(&self) -> &str {
        &self.shared.database
    }

    /// The file of the store (a temporary one for `sqlite::memory:`).
    pub(crate) fn path(&self) -> &Path {
        &self.shared.path
    }

    /// Whether the store is a temporary one (`sqlite::memory:`).
    pub(crate) fn is_temporary(&self) -> bool {
        self.shared.temporary
    }

    /// Runs an operation, in the transaction when there is one.
    pub(crate) async fn execute(&self, operation: Operation, transaction: Option<&Transaction>) -> Result<Reply> {
        match lease_of(transaction) {
            Some(lease) => {
                let deadline = deadline_of(&operation);
                let info = matches!(operation, Operation::Info);
                let reply = lease
                    .run(move |conn| with_deadline(conn, deadline, |conn| engine::write(conn, &operation)))
                    .await?;
                Ok(if info { self.shared.with_file(reply) } else { reply })
            }
            None => self.shared.execute(operation).await,
        }
    }

    /// Runs a read which gives documents as a cursor : a read of a whole collection goes in batches, in the order of
    /// the collection ; other reads give all their documents at once.
    pub(crate) async fn cursor(
        &self,
        operation: Operation,
        transaction: Option<&Transaction>,
    ) -> Result<Cursor<Document>> {
        if lease_of(transaction).is_none()
            && let Operation::Find { collection, spec } = &operation
            && engine::is_plain_scan(spec)
        {
            self.shared.check_open()?;
            let name = collection.clone();
            let (documents, next) = on_thread(&self.shared.readers, move |conn| {
                in_snapshot(conn, None, |conn| engine::scan_batch(conn, &name, 0))
            })
            .await?;
            let next = next.map(|after| next_batch(Arc::clone(&self.shared), collection.clone(), after));
            return Ok(Cursor::from_batches(documents, next));
        }
        match self.execute(operation, transaction).await? {
            Reply::Documents(documents) => Ok(Cursor::from_documents(documents)),
            other => Err(crate::unexpected(&other)),
        }
    }

    /// Opens a transaction : the gate of the writer, then `BEGIN IMMEDIATE`.
    pub(crate) async fn begin(&self) -> Result<Lease> {
        self.shared.check_open()?;
        let guard = self.shared.gate().await?;
        let id = NEXT_LEASE.fetch_add(1, Ordering::Relaxed);
        let state = Arc::new(LeaseState {
            id,
            guard: parking_lot::Mutex::new(Some(guard)),
            aborted: AtomicBool::new(false),
            finished: AtomicBool::new(false),
            expired: AtomicBool::new(false),
            done: tokio::sync::Notify::new(),
        });
        // Made before the `BEGIN` : a begin cut in the middle (its task cancelled) leaves the lease to its drop,
        // which rolls back after it.
        let lease = Lease { shared: Arc::clone(&self.shared), state: Arc::clone(&state) };
        on_thread(&self.shared.writer, move |conn| {
            if !conn.sql.is_autocommit() {
                tracing::error!("the writing connection of the store was left in a transaction : it is rolled back");
                let _ = conn.sql.execute_batch("ROLLBACK");
                conn.forget_catalog();
            }
            conn.sql.execute_batch("BEGIN IMMEDIATE").map_err(sql_error)?;
            conn.lease = Some(id);
            Ok(())
        })
        .await?;
        watch_lease(&self.shared, &state);
        Ok(lease)
    }

    /// Starts the removal of expired documents, every [`TTL_PERIOD`], while the store lives.
    pub(crate) fn start_ttl(&self) {
        let Ok(runtime) = tokio::runtime::Handle::try_current() else { return };
        let shared = Arc::downgrade(&self.shared);
        let mut stop = self.shared.stop.subscribe();
        let period = self.shared.ttl_period;
        runtime.spawn(async move {
            loop {
                tokio::select! {
                    () = tokio::time::sleep(period) => {}
                    _ = stop.changed() => return,
                }
                let Some(shared) = shared.upgrade() else { return };
                if shared.closed.load(Ordering::Acquire) {
                    return;
                }
                match shared.expire().await {
                    Ok(0) => {}
                    Ok(count) => tracing::debug!(count, "expired documents removed from the store"),
                    Err(error) => tracing::warn!(%error, "the removal of expired documents failed"),
                }
            }
        });
    }

    /// Removes the expired documents now : how many.
    pub(crate) async fn expire_now(&self) -> Result<u64> {
        self.shared.expire().await
    }

    /// Runs work on a reading connection, in one snapshot when asked (the tools of the store).
    pub(crate) async fn on_reader<T: Send + 'static>(
        &self,
        snapshot: bool,
        work: impl FnOnce(&mut Conn) -> Result<T> + Send + 'static,
    ) -> Result<T> {
        self.shared.check_open()?;
        if snapshot {
            on_thread(&self.shared.readers, move |conn| in_snapshot(conn, None, work)).await
        } else {
            on_thread(&self.shared.readers, work).await
        }
    }

    /// Runs work on the writing connection, alone (the tools of the store) : outside of any transaction.
    pub(crate) async fn on_writer<T: Send + 'static>(
        &self,
        work: impl FnOnce(&mut Conn) -> Result<T> + Send + 'static,
    ) -> Result<T> {
        self.shared.check_open()?;
        let _gate = self.shared.gate().await?;
        on_thread(&self.shared.writer, work).await
    }

    /// Ends the store : the TTL task stops, a transaction still open after [`GATE_WAIT`] is rolled back, the threads
    /// stop and close their connections (SQLite folds the WAL into the file when the last one closes).
    pub(crate) async fn close(&self) {
        let shared = &self.shared;
        if shared.closed.swap(true, Ordering::AcqRel) {
            return;
        }
        let _ = shared.stop.send(true);
        let gate = shared.gate().await.ok();
        let readers = shared.readers.stop();
        let _ = on_thread(&shared.writer, |conn| {
            if !conn.sql.is_autocommit() {
                let _ = conn.sql.execute_batch("ROLLBACK");
            }
            conn.lease = None;
            run_pragma(&conn.sql, "PRAGMA optimize")
        })
        .await;
        let _ = shared.writer.send(Message::Stop);
        let mut threads: Vec<_> = std::mem::take(&mut *shared.threads.lock());
        threads.extend(readers);
        let _ = tokio::task::spawn_blocking(move || {
            for thread in threads {
                let _ = thread.join();
            }
        })
        .await;
        if shared.temporary {
            // Every connection is closed : the files go now, not when the last clone of the store goes.
            remove_files(&shared.path);
        }
        drop(gate);
    }
}

/// The batch of a read of a whole collection after the place `after`.
fn next_batch(shared: Arc<Shared>, collection: String, after: i64) -> NextBatch {
    NextBatch::new(move || {
        Box::pin(async move {
            shared.check_open()?;
            let name = collection.clone();
            let (documents, next) = on_thread(&shared.readers, move |conn| {
                in_snapshot(conn, None, |conn| engine::scan_batch(conn, &name, after))
            })
            .await?;
            let next = next.map(|after| next_batch(Arc::clone(&shared), collection, after));
            Ok((documents, next))
        })
    })
}

// ───────────────────────────────────────────── transactions ─────────────────────────────────────────────

/// What a lease shares with its watchdog.
struct LeaseState {
    /// Unique in the process : the writer runs a job of a lease only while that lease holds it.
    id: u64,
    /// The gate of the writer, held until the end of the transaction ran on the writer.
    guard: parking_lot::Mutex<Option<tokio::sync::OwnedMutexGuard<()>>>,
    /// An operation failed : the transaction was rolled back.
    aborted: AtomicBool,
    /// Committed, rolled back or ended.
    finished: AtomicBool,
    /// Ended by its limit.
    expired: AtomicBool,
    /// Told when the transaction ends (the watchdog stops).
    done: tokio::sync::Notify,
}

static NEXT_LEASE: AtomicU64 = AtomicU64::new(1);

/// The writing connection held by a transaction, from its `BEGIN IMMEDIATE` to its end.
pub(crate) struct Lease {
    shared: Arc<Shared>,
    state: Arc<LeaseState>,
}

/// Sends the end of a transaction to the writer : the gate is given back once it ran.
fn end_lease(shared: &Shared, state: &LeaseState, commit: bool) -> impl Future<Output = Result<()>> + Send + 'static {
    let guard = state.guard.lock().take();
    let was_aborted = state.aborted.load(Ordering::Acquire);
    let id = state.id;
    state.done.notify_one();
    let queue = shared.writer.clone();
    async move {
        on_thread(&queue, move |conn| {
            let _guard = guard;
            if conn.lease != Some(id) {
                // Ended already (by its limit) : nothing of it is left on the connection.
                return if commit { Err(aborted()) } else { Ok(()) };
            }
            conn.lease = None;
            if commit && !was_aborted && !conn.sql.is_autocommit() {
                return match conn.sql.execute_batch("COMMIT") {
                    Ok(()) => Ok(()),
                    Err(error) => {
                        let _ = conn.sql.execute_batch("ROLLBACK");
                        conn.forget_catalog();
                        Err(sql_error(error))
                    }
                };
            }
            conn.forget_catalog();
            let open = !conn.sql.is_autocommit();
            if open {
                conn.sql.execute_batch("ROLLBACK").map_err(sql_error)?;
            }
            if commit { Err(aborted()) } else { Ok(()) }
        })
        .await
    }
}

/// Ends a transaction which stays open longer than the limit of the store.
fn watch_lease(shared: &Arc<Shared>, state: &Arc<LeaseState>) {
    let Ok(runtime) = tokio::runtime::Handle::try_current() else { return };
    let shared = Arc::downgrade(shared);
    let state = Arc::clone(state);
    let Some(longest) = shared.upgrade().map(|shared| shared.longest) else { return };
    runtime.spawn(async move {
        tokio::select! {
            () = tokio::time::sleep(longest) => {}
            () = state.done.notified() => return,
        }
        if state.finished.swap(true, Ordering::AcqRel) {
            return;
        }
        state.expired.store(true, Ordering::Release);
        state.aborted.store(true, Ordering::Release);
        let Some(shared) = shared.upgrade() else { return };
        tracing::warn!(
            seconds = longest.as_secs(),
            "a transaction of the store stayed open too long : it is rolled back"
        );
        let _ = end_lease(&shared, &state, false).await;
    });
}

impl Lease {
    fn ended(&self) -> Error {
        if self.state.expired.load(Ordering::Acquire) {
            Error::command(
                251,
                "NoSuchTransaction",
                format!("Transaction was aborted : it stayed open longer than {} s.", self.shared.longest.as_secs()),
            )
        } else {
            Error::command(251, "NoSuchTransaction", "Transaction has been committed or aborted already.")
        }
    }

    /// Runs an operation in the transaction. An error ends the transaction, as in MongoDB.
    async fn run<T: Send + 'static>(&self, work: impl FnOnce(&mut Conn) -> Result<T> + Send + 'static) -> Result<T> {
        if self.state.finished.load(Ordering::Acquire) {
            return Err(self.ended().with_label(TRANSIENT_TRANSACTION_ERROR));
        }
        if self.state.aborted.load(Ordering::Acquire) {
            return Err(aborted().with_label(TRANSIENT_TRANSACTION_ERROR));
        }
        let id = self.state.id;
        let ended = self.ended();
        let result = on_thread(&self.shared.writer, move |conn| {
            // The transaction may have been ended meanwhile (by its limit) : its work never runs outside of it.
            if conn.lease != Some(id) {
                return Err(ended);
            }
            work(conn)
        })
        .await;
        if let Err(error) = &result {
            self.state.aborted.store(true, Ordering::Release);
            tracing::debug!(%error, "an operation failed in a transaction : the transaction is rolled back");
            let _ = on_thread(&self.shared.writer, move |conn| {
                if conn.lease == Some(id) && !conn.sql.is_autocommit() {
                    let _ = conn.sql.execute_batch("ROLLBACK");
                }
                conn.forget_catalog();
                Ok(())
            })
            .await;
        }
        result
    }

    /// Commits : what the transaction wrote is stored, at once.
    pub(crate) async fn commit(&self) -> Result<()> {
        if self.state.finished.swap(true, Ordering::AcqRel) {
            return Err(self.ended());
        }
        end_lease(&self.shared, &self.state, true).await
    }

    /// Rolls back : nothing of the transaction is stored.
    pub(crate) async fn rollback(&self) -> Result<()> {
        if self.state.finished.swap(true, Ordering::AcqRel) {
            return Ok(());
        }
        end_lease(&self.shared, &self.state, false).await
    }
}

impl Drop for Lease {
    fn drop(&mut self) {
        if self.state.finished.swap(true, Ordering::AcqRel) {
            return;
        }
        // A transaction dropped without an end (its task cancelled) : rolled back, then the gate is given back.
        let guard = self.state.guard.lock().take();
        let id = self.state.id;
        self.state.done.notify_one();
        let job: Job = Box::new(move |conn| {
            let _guard = guard;
            if conn.lease == Some(id) {
                conn.lease = None;
                conn.forget_catalog();
                if !conn.sql.is_autocommit() {
                    let _ = conn.sql.execute_batch("ROLLBACK");
                }
            }
        });
        let _ = self.shared.writer.send(Message::Run(job));
    }
}

// ───────────────────────────────────────────── opening ─────────────────────────────────────────────

static TEMPORARY: AtomicU64 = AtomicU64::new(0);

fn temporary_path() -> PathBuf {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| since.as_nanos());
    std::env::temp_dir().join(format!(
        "am-store-{}-{nanos}-{}.db",
        std::process::id(),
        TEMPORARY.fetch_add(1, Ordering::Relaxed)
    ))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Role {
    Writer,
    Reader,
}

#[allow(clippy::needless_pass_by_value)] // Given to `map_err`.
fn open_error(path: &Path, error: rusqlite::Error) -> Error {
    match &error {
        rusqlite::Error::SqliteFailure(failure, _) if failure.code == rusqlite::ErrorCode::NotADatabase => {
            Error::url(format!("The file {} is not a SQLite database : it is no store of API Maker.", path.display()))
        }
        rusqlite::Error::SqliteFailure(failure, _) if failure.code == rusqlite::ErrorCode::CannotOpen => {
            Error::store(format!("The store file {} can not be opened : {error}", path.display()))
        }
        _ => sql_error(error),
    }
}

/// Opens a connection to the file, with the settings of its role.
fn connect(path: &Path, options: &StoreOptions, role: Role, temporary: bool) -> Result<Connection> {
    let mut flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    if role == Role::Writer {
        flags |= OpenFlags::SQLITE_OPEN_CREATE;
    }
    let failed = |error| open_error(path, error);
    let connection = Connection::open_with_flags(path, flags).map_err(failed)?;
    connection
        .busy_timeout(Duration::from_millis(u64::from(options.busy_timeout_ms.unwrap_or(5_000))))
        .map_err(failed)?;
    connection.set_prepared_statement_cache_capacity(256);
    let cache_kb = match role {
        Role::Writer => options.cache_kb.unwrap_or(4_096),
        Role::Reader => 2_048,
    };
    connection.pragma_update(None, "cache_size", -i64::from(cache_kb)).map_err(failed)?;
    connection.pragma_update(None, "temp_store", "MEMORY").map_err(failed)?;
    match role {
        Role::Writer => {
            let synchronous = if temporary {
                "OFF"
            } else if options.relaxed_sync {
                "NORMAL"
            } else {
                "FULL"
            };
            connection.pragma_update(None, "synchronous", synchronous).map_err(failed)?;
        }
        Role::Reader => connection.pragma_update(None, "query_only", true).map_err(failed)?,
    }
    Ok(connection)
}

/// The name of the database of a new store : the name of its file (`api_maker` for `data/api_maker.db`).
fn default_database_name(path: &Path, temporary: bool) -> String {
    if temporary {
        return "api_maker".to_owned();
    }
    let stem = path.file_stem().map(|stem| stem.to_string_lossy().into_owned()).unwrap_or_default();
    let name: String =
        stem.chars().filter(|character| !matches!(character, '/' | '\\' | '.' | ' ' | '"' | '$' | '\0')).collect();
    if name.is_empty() { "api_maker".to_owned() } else { name }
}

fn text_of(value: Option<Value>) -> Option<String> {
    match value {
        Some(Value::Text(text)) => Some(text),
        _ => None,
    }
}

/// The problems `PRAGMA quick_check` finds : none when the file is sound.
pub(crate) fn quick_check(connection: &Connection, pragma: &str) -> Result<Vec<String>> {
    let mut statement = connection.prepare(pragma).map_err(sql_error)?;
    let lines: Vec<String> = statement
        .query_map([], |row| row.get::<_, String>(0))
        .map_err(sql_error)?
        .collect::<std::result::Result<_, _>>()
        .map_err(sql_error)?;
    Ok(if lines.len() == 1 && lines[0] == "ok" { Vec::new() } else { lines })
}

/// Sets the WAL : a file which can not have it (a network folder) is refused.
fn set_wal(connection: &Connection, path: &Path) -> Result<()> {
    let mode: String = connection
        .query_row("PRAGMA journal_mode = WAL", [], |row| row.get(0))
        .map_err(|error| open_error(path, error))?;
    if !mode.eq_ignore_ascii_case("wal") {
        return Err(Error::store(format!(
            "The store file {} can not use SQLite's WAL (journal mode '{mode}') : keep it on a local disk.",
            path.display()
        )));
    }
    connection.query_row("PRAGMA journal_size_limit = 67108864", [], |_| Ok(())).map_err(sql_error)?;
    Ok(())
}

/// Checks the file and makes its layout when it is new : the name of its database.
fn prepare(connection: &mut Connection, path: &Path, options: &StoreOptions, temporary: bool) -> Result<String> {
    let count = |sql: &str| -> Result<i64> {
        connection.query_row(sql, [], |row| row.get(0)).map_err(|error| open_error(path, error))
    };
    let tables = count("SELECT count(*) FROM sqlite_schema WHERE type = 'table'")?;
    let ours = count("SELECT count(*) FROM sqlite_schema WHERE type = 'table' AND name = 'am_store_info'")?;
    let made_by = options.made_by.clone().unwrap_or_else(|| format!("am-internal-db {}", am_version::version()));
    if ours == 0 {
        if tables > 0 {
            return Err(Error::url(format!(
                "The file {} is a SQLite database, but no store of API Maker.",
                path.display()
            )));
        }
        if !options.create && !temporary {
            return Err(not_there(path));
        }
        // A new store : what only a new file takes, then its layout.
        connection.pragma_update(None, "auto_vacuum", "INCREMENTAL").map_err(sql_error)?;
        set_wal(connection, path)?;
        let database = options.database.clone().unwrap_or_else(|| default_database_name(path, temporary));
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate).map_err(sql_error)?;
        schema::create(&transaction, &database, &made_by)?;
        transaction.commit().map_err(sql_error)?;
        tracing::info!(file = %path.display(), database, "a new store was made");
        return Ok(database);
    }
    set_wal(connection, path)?;
    let Some(Value::Integer(format)) = schema::info_value(connection, "format")? else {
        return Err(Error::store(format!("The store file {} has no format : it is damaged.", path.display())));
    };
    if format > FORMAT {
        return Err(Error::url(format!(
            "The store file {} has the format {format} : it needs API Maker {} or later (this one reads the format {FORMAT}).",
            path.display(),
            schema::version_of_format(format)
        )));
    }
    if let Some(target) = text_of(schema::info_value(connection, "movedTo")?)
        && !options.ignore_moved
    {
        return Err(Error::url(format!(
            "The data of the store {} moved to {target} : this file is only an old copy. Start API Maker on the new store (am__dataStore).",
            path.display()
        )));
    }
    if options.quick_check {
        let problems = quick_check(connection, "PRAGMA quick_check(10)")?;
        // The check read every page of the file : the cache of the connection keeps none of them for nothing.
        release_memory(connection);
        if !problems.is_empty() {
            return Err(Error::store(format!(
                "The store file {} is damaged : {}. Restore a backup, or run `api_maker_be store check`.",
                path.display(),
                problems.join(" ; ")
            )));
        }
    }
    if format < FORMAT {
        migrate(connection, path, format, FORMAT, MIGRATIONS, !temporary)?;
    }
    Ok(text_of(schema::info_value(connection, "database")?).unwrap_or_else(|| default_database_name(path, temporary)))
}

fn not_there(path: &Path) -> Error {
    Error::url(format!(
        "The store file {} is not there. A store is made only when a setting names it (am__dataStore) : API Maker never makes one by surprise.",
        path.display()
    ))
}

fn open_blocking(location: SqliteLocation, options: &StoreOptions) -> Result<SqliteBackend> {
    let (path, temporary) = match location {
        SqliteLocation::File(path) => (path, false),
        SqliteLocation::Memory => (temporary_path(), true),
    };
    let files = temporary.then(|| Arc::new(TemporaryFiles(path.clone())));
    let existed = std::fs::metadata(&path).is_ok_and(|metadata| metadata.len() > 0);
    if !existed && !options.create && !temporary {
        return Err(not_there(&path));
    }
    if let Some(folder) = path.parent().filter(|folder| !folder.as_os_str().is_empty()) {
        std::fs::create_dir_all(folder).map_err(|error| {
            Error::store(format!("The folder of the store {} can not be made : {error}", folder.display()))
        })?;
    }
    let mut writer = connect(&path, options, Role::Writer, temporary)?;
    let database = prepare(&mut writer, &path, options, temporary)?;
    let most_readers = options.readers.unwrap_or(if temporary { 2 } else { 3 }).max(1);
    let catalog = engine::SharedCatalog::default();
    // The first reader connects now : a file which can not be read is refused at its opening.
    let first_reader = connect(&path, options, Role::Reader, temporary)?;
    let (writer_queue, writer_messages) = mpsc::channel::<Message>();
    let threads = vec![spawn_writer(
        Conn::new(writer, database.clone(), Arc::clone(&catalog), false),
        writer_messages,
        options.idle.unwrap_or(IDLE),
        files.clone(),
    )?];
    let readers = Readers::start(
        first_reader,
        most_readers,
        Opening {
            path: path.clone(),
            options: options.clone(),
            temporary,
            database: database.clone(),
            catalog,
            files: files.clone(),
        },
    )?;
    let (stop, _) = tokio::sync::watch::channel(false);
    Ok(SqliteBackend {
        shared: Arc::new(Shared {
            database,
            path,
            temporary,
            writer: writer_queue,
            readers,
            gate: Arc::new(tokio::sync::Mutex::new(())),
            closed: AtomicBool::new(false),
            stop,
            threads: parking_lot::Mutex::new(threads),
            ttl_period: options.ttl_period.unwrap_or(TTL_PERIOD),
            longest: options.longest_transaction.unwrap_or(crate::transaction::LONGEST),
            _files: files,
        }),
    })
}

/// The thread of the writer : runs the jobs of its queue until it stops, then closes its connection. With nothing to
/// do for `idle` outside a transaction, it gives back the memory of its connection.
fn spawn_writer(
    mut conn: Conn,
    messages: mpsc::Receiver<Message>,
    idle: Duration,
    files: Option<Arc<TemporaryFiles>>,
) -> Result<std::thread::JoinHandle<()>> {
    std::thread::Builder::new()
        .name("am-store-writer".to_owned())
        .stack_size(STACK)
        .spawn(move || {
            let mut rested = false;
            loop {
                match messages.recv_timeout(idle) {
                    Ok(Message::Run(job)) => {
                        job(&mut conn);
                        rested = false;
                    }
                    Ok(Message::Stop) | Err(RecvTimeoutError::Disconnected) => break,
                    Err(RecvTimeoutError::Timeout) => {
                        if !rested && conn.lease.is_none() && conn.sql.is_autocommit() {
                            rest(&mut conn);
                            rested = true;
                        }
                    }
                }
            }
            drop(conn);
            drop(files);
        })
        .map_err(|error| Error::store(format!("a thread of the store could not start : {error}")))
}

// ───────────────────────────────────────────── the format ─────────────────────────────────────────────

/// A step of the format : upgrades a file from the format it follows to the next one, inside the transaction of the
/// upgrade.
pub(crate) type Step = fn(&Connection) -> Result<()>;

/// The steps of the format, by the format each upgrades from. Format 1 is the first : none yet.
pub(crate) const MIGRATIONS: &[(i64, Step)] = &[];

/// Upgrades a file from the format `from` to `to` : a copy of the file first, next to it (`copy`), then every step in
/// one transaction. A step which fails leaves the file as it was. The copy, when one was made.
pub(crate) fn migrate(
    connection: &mut Connection,
    path: &Path,
    from: i64,
    to: i64,
    steps: &[(i64, Step)],
    copy: bool,
) -> Result<Option<PathBuf>> {
    for format in from..to {
        if !steps.iter().any(|(start, _)| *start == format) {
            return Err(Error::store(format!("This API Maker has no upgrade of a store from the format {format}.")));
        }
    }
    let copied = if copy {
        let mut name = path.as_os_str().to_owned();
        name.push(format!(".format{from}-{}.bak", bson::DateTime::now().timestamp_millis()));
        let copy = PathBuf::from(name);
        connection
            .execute("VACUUM INTO ?1", [copy.to_string_lossy().as_ref()])
            .map_err(|error| Error::store(format!("The copy of the store before its upgrade failed : {error}")))?;
        Some(copy)
    } else {
        None
    };
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate).map_err(sql_error)?;
    for format in from..to {
        if let Some((_, step)) = steps.iter().find(|(start, _)| *start == format) {
            step(&transaction)?;
        }
    }
    schema::set_info(&transaction, "format", &Value::Integer(to))?;
    schema::set_info(&transaction, "upgradedAt", &Value::Integer(bson::DateTime::now().timestamp_millis()))?;
    schema::bump_catalog(&transaction)?;
    transaction.commit().map_err(sql_error)?;
    tracing::info!(file = %path.display(), from, to, copy = ?copied, "the store was upgraded to a newer format");
    Ok(copied)
}

#[cfg(test)]
mod tests;
