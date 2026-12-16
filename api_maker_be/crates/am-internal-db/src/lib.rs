//! The one door to API Maker's own data (users, instances, schemas, settings, hooks, logs…).
//!
//! Behind the door, one of three stores :
//!
//! | Store | Keeps the data in | For |
//! |---|---|---|
//! | [`Kind::MongoDb`] | MongoDB, through the `mongodb` driver, as before | several API Maker servers, a database server apart, installations of today |
//! | [`Kind::Embedded`] | a SQLite file inside the process (feature `sqlite`) | one server : no database to run beside API Maker |
//! | [`Kind::Remote`] | nowhere : the agent of a sandbox asks its server, through its pipe | the agents of the sandboxes and of the native runners |
//!
//! The API is the one of the `mongodb` crate : [`Store::collection`] gives a [`Collection`] with the same builders
//! (`find(filter).sort(…).limit(…)`, `update_one(filter, update).upsert(true)`, `find_one_and_update(…)
//! .return_document(ReturnDocument::After)`…), the same results ([`results`]) and a [`Cursor`] which is a `Stream` of
//! documents. A call site changes its import, not its logic.
//!
//! - **Documents keep their free shape** : the embedded store keeps each one whole, as BSON bytes ; a new collection
//!   is made at its first write ; indexes are declared at run time.
//! - **The answers are MongoDB's** : the embedded store answers filters, updates and pipelines with the crate
//!   `am-docdb`, which holds to what a real MongoDB 8.0 answers.
//! - **Transactions** ([`transaction`]) work on both stores : all or nothing across collections, invisible until the
//!   commit ; an operation called while a transaction of its task is open takes part in it, however deep.

pub mod error;
pub mod options;
pub mod transaction;

mod collection;
mod cursor;
mod mongo;
mod operation;
pub mod remote;
#[cfg(feature = "sqlite")]
pub mod sqlite;
pub mod tools;
pub mod url;

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use bson::Document;

pub use collection::{
    Aggregate, Collection, CountDocuments, CreateIndex, CreateIndexes, DeleteMany, DeleteOne, Distinct, DropCollection,
    DropIndex, DropIndexes, EstimatedDocumentCount, Find, FindOne, FindOneAndDelete, FindOneAndReplace,
    FindOneAndUpdate, InsertMany, InsertOne, ListIndexNames, ListIndexes, ReplaceOne, UpdateMany, UpdateOne,
};
pub use cursor::Cursor;
pub use error::{Error, ErrorKind, Result};
pub use operation::{FindSpec, MAX_DOCUMENT_SIZE, Modify, Operation, Reply, UpdateModifications};
pub use options::IndexModel;
pub use transaction::{Transaction, current as current_transaction, in_transaction, scoped};

/// What keeps the data.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// MongoDB.
    MongoDb,
    /// The embedded store : a SQLite file inside the process.
    Embedded,
    /// The server of an agent, asked through its pipe.
    Remote,
}

impl Kind {
    /// Its name, as `api_maker_be store info` and the admin panel say it.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::MongoDb => "mongodb",
            Self::Embedded => "embedded",
            Self::Remote => "remote",
        }
    }
}

/// How a store is opened.
#[derive(Debug, Clone, Default)]
pub struct StoreOptions {
    /// The folder a relative `sqlite:` path is relative to (`--appRoot`) ; the current folder when `None`.
    pub app_root: Option<std::path::PathBuf>,
    /// Make the file of an embedded store when it is not there (a setting names it). A store which is not there and
    /// is not to be made is an error : never a store by surprise.
    pub create: bool,
    /// Open even a store marked as moved (`api_maker_be store …` reads the old store of a move).
    pub ignore_moved: bool,
    /// The kilobytes of the page cache of the writing connection of an embedded store (4096 by default).
    pub cache_kb: Option<u32>,
    /// How long a write waits for another process holding the file (5000 ms by default).
    pub busy_timeout_ms: Option<u32>,
    /// How many reading connections an embedded store keeps (3 by default).
    pub readers: Option<usize>,
    /// `synchronous=NORMAL` instead of `FULL` : the file of the logs, where the last writes before a power cut may be
    /// lost.
    pub relaxed_sync: bool,
    /// Who makes a new embedded store (`api_maker_be 4.5.0`), kept in it.
    pub made_by: Option<String>,
    /// The name of the database of a new embedded store (in the text of a duplicate key) : the name of its file by
    /// default (`api_maker` for `data/api_maker.db`).
    pub database: Option<String>,
    /// SQLite's `quick_check` of an embedded store at its opening : a damaged file is refused.
    pub quick_check: bool,
    /// How often an embedded store removes its expired documents (60 s by default).
    pub ttl_period: Option<std::time::Duration>,
    /// How long a transaction of an embedded store may stay open ([`transaction::LONGEST`] by default).
    pub longest_transaction: Option<std::time::Duration>,
    /// How long a thread of an embedded store has nothing to do before it gives back the memory of its connection, and
    /// a reader which is not the last one ends (30 s by default).
    pub idle: Option<std::time::Duration>,
}

/// One store, cheap to clone : every clone is the same store.
#[derive(Clone)]
pub struct Store {
    inner: Arc<Inner>,
}

struct Inner {
    /// Unique in the process : a transaction belongs to one store.
    id: u64,
    /// The name of the database (in the text of a duplicate key : `<database>.<collection>`).
    name: String,
    backend: Backend,
}

pub(crate) enum Backend {
    Mongo(mongo::MongoBackend),
    #[cfg(feature = "sqlite")]
    Sqlite(sqlite::SqliteBackend),
    Remote(remote::RemoteBackend),
}

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

impl std::fmt::Debug for Store {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Store").field("kind", &self.kind()).field("name", &self.inner.name).finish()
    }
}

impl Store {
    fn with_backend(name: String, backend: Backend) -> Self {
        Self { inner: Arc::new(Inner { id: NEXT_ID.fetch_add(1, Ordering::Relaxed), name, backend }) }
    }

    /// Opens the store a URL names : `mongodb://…`, `mongodb+srv://…` (the database is the path of the URL),
    /// `sqlite:<file>` (relative to [`StoreOptions::app_root`], or absolute), `sqlite::memory:`.
    ///
    /// # Errors
    ///
    /// A URL of another kind, a MongoDB URL without a database, a SQLite file which is not there (unless
    /// [`StoreOptions::create`]), a file of a newer format, a store marked as moved ; an embedded store in a program
    /// built without it.
    pub async fn open(url: &str, options: &StoreOptions) -> Result<Self> {
        match url::parse(url, options.app_root.as_deref())? {
            url::Target::MongoDb(connection) => {
                let (backend, name) = mongo::MongoBackend::connect(&connection).await?;
                Ok(Self::with_backend(name, Backend::Mongo(backend)))
            }
            url::Target::Sqlite(location) => Self::open_sqlite(location, options).await,
        }
    }

    #[cfg(feature = "sqlite")]
    async fn open_sqlite(location: url::SqliteLocation, options: &StoreOptions) -> Result<Self> {
        let backend = sqlite::SqliteBackend::open(location, options).await?;
        backend.start_ttl();
        let name = backend.database_name().to_owned();
        Ok(Self::with_backend(name, Backend::Sqlite(backend)))
    }

    #[cfg(not(feature = "sqlite"))]
    #[allow(clippy::unused_async)]
    async fn open_sqlite(_location: url::SqliteLocation, _options: &StoreOptions) -> Result<Self> {
        Err(Error::url("This program was built without the embedded store (SQLite) : use a mongodb:// store."))
    }

    /// A store on a database of the MongoDB driver which is connected already.
    #[must_use]
    pub fn from_mongo(database: mongodb::Database) -> Self {
        let name = database.name().to_owned();
        Self::with_backend(name, Backend::Mongo(mongo::MongoBackend::new(database)))
    }

    /// The store of an agent : every operation is asked of its server through `asker`.
    #[must_use]
    pub fn remote(asker: Arc<dyn remote::Asker>, name: impl Into<String>) -> Self {
        Self::with_backend(name.into(), Backend::Remote(remote::RemoteBackend::new(asker)))
    }

    /// What keeps the data.
    #[must_use]
    pub fn kind(&self) -> Kind {
        match &self.inner.backend {
            Backend::Mongo(_) => Kind::MongoDb,
            #[cfg(feature = "sqlite")]
            Backend::Sqlite(_) => Kind::Embedded,
            Backend::Remote(_) => Kind::Remote,
        }
    }

    /// The name of the database.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.inner.name
    }

    pub(crate) fn id(&self) -> u64 {
        self.inner.id
    }

    pub(crate) fn backend(&self) -> &Backend {
        &self.inner.backend
    }

    /// The database of the MongoDB driver, with the MongoDB store : for what only MongoDB has (its profiler, its
    /// statistics), in tests and diagnostics.
    #[must_use]
    pub fn mongo_database(&self) -> Option<&mongodb::Database> {
        match &self.inner.backend {
            Backend::Mongo(backend) => Some(backend.database()),
            _ => None,
        }
    }

    /// A collection. It is made at its first write, as in MongoDB.
    #[must_use]
    pub fn collection<T>(&self, name: &str) -> Collection<T> {
        Collection::new(self.clone(), name)
    }

    /// Asks the store whether it is there.
    ///
    /// # Errors
    ///
    /// When the store can not be reached.
    pub async fn ping(&self) -> Result<()> {
        self.execute(Operation::Ping).await.map(|_| ())
    }

    /// The names of the collections.
    ///
    /// # Errors
    ///
    /// When the store fails.
    pub async fn list_collection_names(&self) -> Result<Vec<String>> {
        match self.execute(Operation::ListCollections).await? {
            Reply::Names(names) => Ok(names),
            other => Err(unexpected(&other)),
        }
    }

    /// Makes a collection, empty. A collection which is there already is an error, as in MongoDB (48).
    ///
    /// # Errors
    ///
    /// When it is there already, or the store fails.
    pub async fn create_collection(&self, name: &str) -> Result<()> {
        self.execute(Operation::CreateCollection { collection: name.to_owned() }).await.map(|_| ())
    }

    /// Removes every collection.
    ///
    /// # Errors
    ///
    /// When the store fails.
    pub async fn drop(&self) -> Result<()> {
        self.execute(Operation::DropDatabase).await.map(|_| ())
    }

    /// Opens a transaction : see [`transaction`].
    ///
    /// # Errors
    ///
    /// A MongoDB which is no replica set ; a store which fails ; an agent's store (it has no transactions).
    pub async fn start_transaction(&self) -> Result<Transaction> {
        Transaction::start(self).await
    }

    /// Runs `work` in a transaction, done again while its failure passes (`TransientTransactionError`), committed
    /// when it gives `Ok`, rolled back when it gives `Err`.
    ///
    /// # Errors
    ///
    /// What the work gives ; a commit which fails.
    pub async fn transaction<T, F, Fut>(&self, work: F) -> Result<T>
    where
        F: Fn() -> Fut,
        Fut: std::future::Future<Output = Result<T>>,
    {
        transaction::run(self, work).await
    }

    /// Runs an operation, in the transaction of the task when it is one of this store.
    ///
    /// # Errors
    ///
    /// What the store says.
    pub async fn execute(&self, operation: Operation) -> Result<Reply> {
        if !matches!(self.inner.backend, Backend::Mongo(_)) {
            // The driver checks these itself for the MongoDB store.
            operation.check()?;
        }
        let transaction = transaction::current().filter(|transaction| transaction.store_id() == self.id());
        let written = if operation.writes() { operation.collection().map(str::to_owned) } else { None };
        let reply = match &self.inner.backend {
            Backend::Mongo(backend) => backend.execute(operation, transaction.as_ref()).await,
            #[cfg(feature = "sqlite")]
            Backend::Sqlite(backend) => backend.execute(operation, transaction.as_ref()).await,
            Backend::Remote(backend) => {
                if transaction.is_some() {
                    return Err(Error::store("the store of an agent has no transactions"));
                }
                backend.execute(operation).await
            }
        };
        if let Some(transaction) = &transaction {
            transaction.note(written.as_deref(), &reply);
        }
        reply
    }

    /// Runs a read which gives documents as a cursor.
    pub(crate) async fn cursor(&self, operation: Operation) -> Result<Cursor<Document>> {
        let transaction = transaction::current().filter(|transaction| transaction.store_id() == self.id());
        let opened = match &self.inner.backend {
            Backend::Mongo(backend) => backend.cursor(operation, transaction.as_ref()).await,
            #[cfg(feature = "sqlite")]
            Backend::Sqlite(backend) => backend.cursor(operation, transaction.as_ref()).await,
            Backend::Remote(backend) => match backend.execute(operation).await? {
                Reply::Documents(documents) => Ok(Cursor::from_documents(documents)),
                other => Err(unexpected(&other)),
            },
        };
        if let (Some(transaction), Err(error)) = (&transaction, &opened)
            && error.is_transient()
        {
            transaction.set_passing();
        }
        opened
    }

    /// The statistics of the store : its kind, its collections with their counts, its size.
    ///
    /// # Errors
    ///
    /// When the store fails.
    pub async fn info(&self) -> Result<Document> {
        match self.execute(Operation::Info).await? {
            Reply::One(Some(info)) => Ok(info),
            other => Err(unexpected(&other)),
        }
    }

    /// Removes the expired documents (TTL indexes) now, as the store does by itself every minute : how many. MongoDB
    /// removes them by itself : 0.
    ///
    /// # Errors
    ///
    /// When the store fails.
    pub async fn expire_now(&self) -> Result<u64> {
        match &self.inner.backend {
            #[cfg(feature = "sqlite")]
            Backend::Sqlite(backend) => backend.expire_now().await,
            Backend::Mongo(_) | Backend::Remote(_) => Ok(0),
        }
    }

    /// Copies an embedded store into one file while it runs (SQLite's online backup), with the SHA-256 of the copy.
    /// A file which is there already is never overwritten.
    ///
    /// # Errors
    ///
    /// A store which is not embedded ; a target which is there ; a copy which fails.
    #[cfg(feature = "sqlite")]
    pub async fn backup(&self, to: &std::path::Path) -> Result<sqlite::Backup> {
        self.embedded()?.backup(to).await
    }

    /// Checks an embedded store : SQLite's `integrity_check`, then every document and every key of its indexes.
    ///
    /// # Errors
    ///
    /// A store which is not embedded ; a store which fails.
    #[cfg(feature = "sqlite")]
    pub async fn check(&self) -> Result<sqlite::Checked> {
        self.embedded()?.check().await
    }

    /// Compacts an embedded store (SQLite's `VACUUM`) : the sizes of its file before and after.
    ///
    /// # Errors
    ///
    /// A store which is not embedded ; a store which fails.
    #[cfg(feature = "sqlite")]
    pub async fn compact(&self) -> Result<(u64, u64)> {
        self.embedded()?.compact().await
    }

    /// Marks an embedded store as moved to another store (`None` removes the mark) : a server started on it refuses
    /// it and says where the data went.
    ///
    /// # Errors
    ///
    /// A store which is not embedded ; a store which fails.
    #[cfg(feature = "sqlite")]
    pub async fn mark_moved(&self, to: Option<&str>) -> Result<()> {
        self.embedded()?.mark_moved(to.map(str::to_owned)).await
    }

    #[cfg(feature = "sqlite")]
    fn embedded(&self) -> Result<&sqlite::SqliteBackend> {
        match &self.inner.backend {
            Backend::Sqlite(backend) => Ok(backend),
            Backend::Mongo(_) | Backend::Remote(_) => {
                Err(Error::new(ErrorKind::Unsupported("only an embedded store (SQLite) has this tool".to_owned()), &[]))
            }
        }
    }

    /// Whether the store is a temporary embedded one (`sqlite::memory:`) : its file goes with it.
    #[must_use]
    pub fn is_temporary(&self) -> bool {
        match &self.inner.backend {
            #[cfg(feature = "sqlite")]
            Backend::Sqlite(backend) => backend.is_temporary(),
            Backend::Mongo(_) | Backend::Remote(_) => false,
        }
    }

    /// The file of an embedded store (a temporary one for `sqlite::memory:`).
    #[must_use]
    pub fn file(&self) -> Option<&std::path::Path> {
        match &self.inner.backend {
            #[cfg(feature = "sqlite")]
            Backend::Sqlite(backend) => Some(backend.path()),
            Backend::Mongo(_) | Backend::Remote(_) => None,
        }
    }

    /// Stops the background work of the store (the deletion of expired documents) and closes an embedded file. The
    /// store answers nothing after.
    pub async fn close(&self) {
        match &self.inner.backend {
            #[cfg(feature = "sqlite")]
            Backend::Sqlite(backend) => backend.close().await,
            Backend::Mongo(_) | Backend::Remote(_) => {}
        }
    }
}

/// The error of a reply of another kind than the one the operation gives : a store which answers wrong.
pub(crate) fn unexpected(reply: &Reply) -> Error {
    Error::store(format!("the store answered with another kind of reply : {reply:?}"))
}
