//! Transactions, the same on every store :
//!
//! 1. **All or nothing**, across any number of collections and documents.
//! 2. **Snapshot isolation** : a transaction reads the data as it was when it began, plus its own writes ; nobody
//!    else sees its writes before the commit.
//! 3. **Conflicts are told, never hidden** : an operation which fails for a reason which passes carries the label
//!    `TransientTransactionError`, and who opened the transaction is told ([`scoped`]) so the work can be done again.
//! 4. **The transaction of a task** : every operation called while [`scoped`] runs its work takes part in it, however
//!    deep. Work spawned onto other tasks does not.
//!
//! | | MongoDB | Embedded (SQLite) |
//! |---|---|---|
//! | Begin | a session and `startTransaction` | the writing connection, `BEGIN IMMEDIATE` |
//! | Two writers | `TransientTransactionError` | one writer at a time : the other waits |
//! | Longest | 60 s (the server's limit) | [`LONGEST`] |

use std::collections::BTreeSet;
use std::future::Future;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use crate::error::{TRANSIENT_TRANSACTION_ERROR, UNKNOWN_TRANSACTION_COMMIT_RESULT};
use crate::{Backend, Error, Reply, Result, Store};

/// The longest an embedded transaction may stay open by default : one which hangs is rolled back
/// ([`crate::StoreOptions::longest_transaction`]).
pub const LONGEST: Duration = Duration::from_secs(10 * 60);

/// How many times the work of [`Store::transaction`] is done again while its failure passes.
const MOST_ATTEMPTS: usize = 10;

tokio::task_local! {
    static CURRENT: Transaction;
}

/// An open transaction : cheap to clone, every clone is the same transaction.
#[derive(Clone)]
pub struct Transaction {
    inner: Arc<Inner>,
}

struct Inner {
    store: Store,
    state: State,
    passing: AtomicBool,
    finished: AtomicBool,
    written: parking_lot::Mutex<BTreeSet<String>>,
    started: Instant,
}

/// What a transaction holds on its store. The door is where a session of the driver is allowed.
#[allow(clippy::disallowed_types)]
pub(crate) enum State {
    /// A session of the driver in a transaction.
    Mongo(Box<tokio::sync::Mutex<mongodb::ClientSession>>),
    /// The writing connection of an embedded store, in `BEGIN IMMEDIATE`.
    #[cfg(feature = "sqlite")]
    Sqlite(crate::sqlite::Lease),
}

impl std::fmt::Debug for Transaction {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Transaction")
            .field("store", &self.inner.store)
            .field("passing", &self.passing())
            .field("finished", &self.inner.finished.load(Ordering::Relaxed))
            .finish()
    }
}

impl Transaction {
    pub(crate) async fn start(store: &Store) -> Result<Self> {
        let state = match store.backend() {
            Backend::Mongo(backend) => {
                let mut session = backend.database().client().start_session().await?;
                session.start_transaction().await?;
                State::Mongo(Box::new(tokio::sync::Mutex::new(session)))
            }
            #[cfg(feature = "sqlite")]
            Backend::Sqlite(backend) => State::Sqlite(backend.begin().await?),
            Backend::Remote(_) => return Err(Error::store("the store of an agent has no transactions")),
        };
        Ok(Self {
            inner: Arc::new(Inner {
                store: store.clone(),
                state,
                passing: AtomicBool::new(false),
                finished: AtomicBool::new(false),
                written: parking_lot::Mutex::new(BTreeSet::new()),
                started: Instant::now(),
            }),
        })
    }

    pub(crate) fn store_id(&self) -> u64 {
        self.inner.store.id()
    }

    pub(crate) fn state(&self) -> &State {
        &self.inner.state
    }

    /// Whether an operation of the transaction failed for a reason which passes : the work can be done again in a
    /// new transaction, nothing of it was stored.
    #[must_use]
    pub fn passing(&self) -> bool {
        self.inner.passing.load(Ordering::Relaxed)
    }

    pub(crate) fn set_passing(&self) {
        self.inner.passing.store(true, Ordering::Relaxed);
    }

    /// Notes what an operation of the transaction gave : a failure which passes, a collection written.
    pub(crate) fn note(&self, written: Option<&str>, reply: &Result<Reply>) {
        match reply {
            Err(error) if error.is_transient() => self.set_passing(),
            Ok(_) => {
                if let Some(collection) = written {
                    self.inner.written.lock().insert(collection.to_owned());
                }
            }
            Err(_) => {}
        }
    }

    /// The collections the transaction wrote : to be told to the caches of every process after the commit.
    #[must_use]
    pub fn written(&self) -> Vec<String> {
        self.inner.written.lock().iter().cloned().collect()
    }

    /// How long the transaction has been open.
    #[must_use]
    pub fn elapsed(&self) -> Duration {
        self.inner.started.elapsed()
    }

    /// Commits. A commit of MongoDB whose answer was lost is tried again, as the drivers do.
    ///
    /// # Errors
    ///
    /// A commit which fails : nothing of the transaction was stored, unless the error carries
    /// `UnknownTransactionCommitResult` after every try.
    pub async fn commit(&self) -> Result<()> {
        if self.inner.finished.swap(true, Ordering::SeqCst) {
            return Err(Error::store("the transaction is finished already"));
        }
        match &self.inner.state {
            State::Mongo(session) => {
                let mut session = session.lock().await;
                let mut tries = 0;
                loop {
                    tries += 1;
                    match session.commit_transaction().await {
                        Ok(()) => return Ok(()),
                        Err(error) if error.contains_label(UNKNOWN_TRANSACTION_COMMIT_RESULT) && tries < 3 => {}
                        Err(error) => return Err(error.into()),
                    }
                }
            }
            #[cfg(feature = "sqlite")]
            State::Sqlite(lease) => lease.commit().await,
        }
    }

    /// Rolls back : nothing of the transaction is stored.
    ///
    /// # Errors
    ///
    /// When the store fails to roll back (the transaction ends anyway).
    pub async fn abort(&self) -> Result<()> {
        if self.inner.finished.swap(true, Ordering::SeqCst) {
            return Ok(());
        }
        match &self.inner.state {
            State::Mongo(session) => {
                session.lock().await.abort_transaction().await?;
                Ok(())
            }
            #[cfg(feature = "sqlite")]
            State::Sqlite(lease) => lease.rollback().await,
        }
    }
}

/// The transaction of the task, when there is one.
#[must_use]
pub fn current() -> Option<Transaction> {
    CURRENT.try_with(Clone::clone).ok()
}

/// Whether the task works in a transaction.
#[must_use]
pub fn in_transaction() -> bool {
    CURRENT.try_with(|_| ()).is_ok()
}

/// Runs work in a transaction : every operation of its store the work calls takes part in it. Gives what the work
/// gives, and whether the transaction failed on the way for a reason which passes.
pub async fn scoped<F: IntoFuture>(transaction: &Transaction, work: F) -> (F::Output, bool) {
    let output = CURRENT.scope(transaction.clone(), work.into_future()).await;
    (output, transaction.passing())
}

/// [`Store::transaction`].
pub(crate) async fn run<T, F, Fut>(store: &Store, work: F) -> Result<T>
where
    F: Fn() -> Fut,
    Fut: Future<Output = Result<T>>,
{
    let mut attempt = 0;
    loop {
        attempt += 1;
        let transaction = store.start_transaction().await?;
        let (result, passing) = scoped(&transaction, work()).await;
        match result {
            Ok(value) => match transaction.commit().await {
                Ok(()) => return Ok(value),
                Err(error) if error.is_transient() && attempt < MOST_ATTEMPTS => continue,
                Err(error) => return Err(error),
            },
            Err(error) => {
                let _ = transaction.abort().await;
                if (passing || error.is_transient()) && attempt < MOST_ATTEMPTS {
                    tokio::time::sleep(Duration::from_millis(5 * u64::try_from(attempt).unwrap_or(1))).await;
                    continue;
                }
                return Err(if passing && !error.is_transient() {
                    error.with_label(TRANSIENT_TRANSACTION_ERROR)
                } else {
                    error
                });
            }
        }
    }
}
