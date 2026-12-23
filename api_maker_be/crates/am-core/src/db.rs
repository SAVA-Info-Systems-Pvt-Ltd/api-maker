//! The transaction a piece of work writes API Maker's own collections in (the `session` the Node.js backend hands to
//! `MR` and to the requests it builds for a pull of git) : a transaction of the store of API Maker (`am-internal-db`),
//! on MongoDB or on the embedded store alike.
//!
//! The transaction belongs to the task : the routes of the models and their steps run in it as they are, and every
//! read and write of API Maker's collections on the way takes part in it (the store finds the transaction of the
//! task by itself), so what the pull wrote is what its next steps read, and nothing of it is seen outside before it
//! commits. Without a transaction they run as they always do. Work spawned onto other tasks does not take part.
//!
//! A store ends a transaction by itself when what it stands on moves under it (MongoDB : a collection it writes gets
//! an index, another write takes a document first ; both : an operation of it fails). What it then answers is marked
//! as passing (`TransientTransactionError`) : nothing was stored, and the same work done again goes through. The
//! store notes that on the transaction, and who opened it is told ([`scoped`]) so it can do the work again.

use std::collections::HashMap;
use std::future::Future;
use std::sync::Arc;

use bson::Document;

pub use am_internal_db::Transaction;

/// What a transaction read of a collection, by what it asked for.
type Reads = HashMap<String, Arc<[Arc<Document>]>>;

tokio::task_local! {
    /// What the transaction of the task read of the collections it reads again and again ([`REMEMBERED`]), until it
    /// writes them.
    static READS: Arc<parking_lot::Mutex<HashMap<String, Reads>>>;
}

/// The collections whose reads a transaction remembers : the ones every save of an item reads the same way (the
/// account of the item, the utility classes its code runs with), which a transaction that saves thousands of items
/// would ask the store for thousands of times. What the transaction writes of them is forgotten at once
/// ([`forget`], called where every write of API Maker's collections is told to the caches).
const REMEMBERED: [&str; 2] = ["am_users", "am_utility_classes"];

/// The transaction the task writes in, when there is one.
#[must_use]
pub fn session() -> Option<Transaction> {
    am_internal_db::current_transaction()
}

/// Runs work in a transaction : what the work gives, and whether the store ended the transaction on the way for a
/// reason which passes (the work can be done again in a new transaction : nothing of it was stored).
pub async fn scoped<F: Future>(transaction: &Transaction, work: F) -> (F::Output, bool) {
    let reads = Arc::new(parking_lot::Mutex::new(HashMap::new()));
    am_internal_db::scoped(transaction, READS.scope(reads, work)).await
}

/// What the transaction of the task found when it asked a collection for `asked` before, when it wrote nothing of
/// the collection since.
#[must_use]
pub fn remembered(collection: &str, asked: &str) -> Option<Arc<[Arc<Document>]>> {
    if !REMEMBERED.contains(&collection) {
        return None;
    }
    READS.try_with(|reads| reads.lock().get(collection)?.get(asked).cloned()).ok().flatten()
}

/// Keeps what the transaction of the task found when it asked a collection for `asked`.
pub fn remember(collection: &str, asked: String, found: &Arc<[Arc<Document>]>) {
    if !REMEMBERED.contains(&collection) {
        return;
    }
    let _ = READS.try_with(|reads| {
        reads.lock().entry(collection.to_owned()).or_default().insert(asked, Arc::clone(found));
    });
}

/// The transaction of the task wrote a collection : what it read of it before is not what is there any more.
pub fn forget(collection: &str) {
    let _ = READS.try_with(|reads| {
        reads.lock().remove(collection);
    });
}

/// Whether what the store answered ends a transaction for a reason which passes (`TransientTransactionError`).
#[must_use]
pub fn is_passing(error: &am_internal_db::Error) -> bool {
    error.is_transient()
}

/// Every document of a `find` or an `aggregate` of API Maker's store, in the transaction of the task when there is
/// one (as every operation of the store is).
///
/// # Errors
///
/// What the store says.
pub async fn all<R>(read: R) -> am_internal_db::Result<Vec<Document>>
where
    R: std::future::IntoFuture<Output = am_internal_db::Result<am_internal_db::Cursor<Document>>>,
{
    futures_util::TryStreamExt::try_collect(read.await?).await
}

#[cfg(test)]
mod tests {
    use bson::doc;

    use super::*;

    #[tokio::test]
    async fn a_transaction_remembers_what_it_read_until_it_writes_it() {
        let Some((app, _root)) = crate::testing::app_on_store_with("db_reads", &[]).await else { return };
        let database = app.meta.database();
        let (users, groups) =
            (database.collection::<Document>("am_users"), database.collection::<Document>("am_groups"));
        users.insert_one(doc! { "_id": 1, "name": "first" }).await.expect("inserted");
        groups.insert_one(doc! { "_id": 1, "name": "first" }).await.expect("inserted");

        let transaction = database.start_transaction().await.expect("a transaction");
        let ((), passing) = scoped(&transaction, async {
            let name = |found: &Option<Arc<Document>>| {
                found.as_ref().and_then(|found| found.get_str("name").ok()).map(str::to_owned)
            };
            // The account of every item a pull saves is asked for the same way : the store is asked once.
            let first = app.find_one("am_users", doc! { "_id": 1 }).await.expect("read");
            users.update_one(doc! { "_id": 1 }, doc! { "$set": { "name": "second" } }).await.expect("updated");
            let again = app.find_one("am_users", doc! { "_id": 1 }).await.expect("read");
            assert_eq!(
                (name(&first).as_deref(), name(&again).as_deref()),
                (Some("first"), Some("first")),
                "what was read is remembered"
            );
            // Another question is another read.
            assert_eq!(app.find("am_users", doc! { "name": "second" }).await.expect("read").len(), 1);
            // Every write of API Maker's collections is told : what was read of the collection is forgotten.
            crate::sites::written(&app, "am_users").await;
            assert_eq!(
                name(&app.find_one("am_users", doc! { "_id": 1 }).await.expect("read")).as_deref(),
                Some("second")
            );
            // A collection which changes with every item is read each time.
            let group = app.find_one("am_groups", doc! { "_id": 1 }).await.expect("read");
            groups.update_one(doc! { "_id": 1 }, doc! { "$set": { "name": "second" } }).await.expect("updated");
            let group_again = app.find_one("am_groups", doc! { "_id": 1 }).await.expect("read");
            assert_eq!((name(&group).as_deref(), name(&group_again).as_deref()), (Some("first"), Some("second")));
        })
        .await;
        assert!(!passing);
        transaction.abort().await.expect("rolled back");
        // Nothing of the transaction was stored.
        let user = users.find_one(doc! { "_id": 1 }).await.expect("read").expect("there");
        assert_eq!(user.get_str("name").ok(), Some("first"));
        // Outside a transaction nothing is remembered here, and nothing breaks.
        assert_eq!(remembered("am_users", "anything"), None);
        remember("am_users", "anything".to_owned(), &Arc::from(Vec::new()));
        forget("am_users");
        crate::testing::drop_database(&app).await;
    }

    /// The reads every request makes go by their fields, not by a filter. In a transaction they see what it wrote, and what is
    /// kept for the others stays as it was.
    #[tokio::test]
    async fn a_transaction_sees_what_it_wrote_when_it_reads_by_fields_too() {
        use am_meta::Is;
        let Some((app, _root)) = crate::testing::app_on_store_with("db_by_fields", &[]).await else { return };
        let database = app.meta.database();
        let groups = database.collection::<Document>("am_groups");
        groups.insert_one(doc! { "_id": 1, "active": true, "name": "first" }).await.expect("inserted");
        let is_there = async |name: &'static str| {
            let fields = [("active", Is::Flag(true)), ("name", Is::Text(name))];
            let one = app.find_one_by("am_groups", &fields).await.expect("read").is_some();
            let many = app.find_by("am_groups", &fields).await.expect("read").len();
            assert_eq!(usize::from(one), many, "{name}");
            one
        };
        // (It is kept from now on.)
        assert!(is_there("first").await && !is_there("second").await);
        let transaction = database.start_transaction().await.expect("a transaction");
        let ((), _) = scoped(&transaction, async {
            groups.update_one(doc! { "_id": 1 }, doc! { "$set": { "name": "second" } }).await.expect("updated");
            assert!(!is_there("first").await && is_there("second").await, "in the transaction");
        })
        .await;
        transaction.abort().await.expect("rolled back");
        assert!(is_there("first").await && !is_there("second").await, "it was rolled back");
        crate::testing::drop_database(&app).await;
    }

    #[tokio::test]
    async fn an_error_in_a_transaction_says_that_the_work_can_be_done_again() {
        let Some((app, _root)) = crate::testing::app_on_store_with("db_error", &[]).await else { return };
        let database = app.meta.database().clone();
        let items = database.collection::<Document>("items");
        items.insert_one(doc! { "_id": 1 }).await.expect("inserted");
        let transaction = database.start_transaction().await.expect("a transaction");
        let (answers, passing) = scoped(&transaction, async {
            let duplicate = items.insert_one(doc! { "_id": 1 }).await;
            let after = items.insert_one(doc! { "_id": 2 }).await;
            (duplicate.is_err(), after.err().is_some_and(|error| is_passing(&error)))
        })
        .await;
        assert_eq!(answers, (true, true), "an error ends the transaction, what follows passes");
        assert!(passing);
        let _ = transaction.abort().await;
        assert_eq!(items.count_documents(doc! {}).await.expect("counted"), 1);
        crate::testing::drop_database(&app).await;
    }
}
