//! Moving API Maker's data between two stores, whatever they are (`api_maker_be store copy|verify`) : every collection
//! with its indexes, in batches, then the proof that both hold the same : per collection, its count, a SHA-256 of its
//! documents in the order of `_id`, and its indexes.

use bson::{Bson, Document, doc};
use futures_util::TryStreamExt as _;
use sha2::Digest as _;

use crate::{Error, Operation, Result, Store};

/// How a copy goes.
#[derive(Debug, Clone)]
pub struct CopyOptions {
    /// Documents per batch.
    pub batch: usize,
    /// The collections copied : every one when empty.
    pub only: Vec<String>,
    /// The collections left out.
    pub skip: Vec<String>,
    /// The target ends holding what the source holds : a collection it holds documents of is emptied first, and the
    /// collections only it has (among `only` and `skip`) are dropped. Without it the copy refuses a collection the
    /// target holds documents of : two sets of data are never mixed.
    pub replace: bool,
}

impl Default for CopyOptions {
    fn default() -> Self {
        Self { batch: 1_000, only: Vec::new(), skip: Vec::new(), replace: false }
    }
}

/// Where a copy is : the collection, its documents copied so far, and how many it holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Progress {
    /// The collection.
    pub collection: String,
    /// Its documents copied so far.
    pub copied: u64,
    /// How many it holds (estimated).
    pub total: u64,
}

/// What a copy did with a collection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Copied {
    /// The collection.
    pub collection: String,
    /// Its documents copied.
    pub documents: u64,
    /// Its indexes made on the target (`_id` aside).
    pub indexes: usize,
}

/// What a collection holds, as two stores are compared.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Summary {
    /// Its documents.
    pub count: u64,
    /// The SHA-256 of its documents (their BSON bytes) in the order of `_id`, in hex.
    pub sha256: String,
    /// Its indexes, each as its name, its key and the options which decide what it holds.
    pub indexes: Vec<String>,
}

/// A collection of two stores.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Compared {
    /// The collection.
    pub collection: String,
    /// What the first store holds of it (`None` : it has no such collection).
    pub from: Option<Summary>,
    /// What the second store holds of it.
    pub to: Option<Summary>,
}

impl Compared {
    /// Whether both stores hold the same documents and indexes.
    #[must_use]
    pub fn same(&self) -> bool {
        self.from == self.to
    }
}

/// The collections of a store a copy or a comparison looks at : sorted, without MongoDB's own (`system.*`).
async fn names_of(store: &Store, only: &[String], skip: &[String]) -> Result<Vec<String>> {
    let mut names: Vec<String> = store
        .list_collection_names()
        .await?
        .into_iter()
        .filter(|name| !name.starts_with("system."))
        .filter(|name| only.is_empty() || only.contains(name))
        .filter(|name| !skip.contains(name))
        .collect();
    names.sort();
    Ok(names)
}

/// The specification of an index as another store takes it : without what MongoDB adds of its own (`ns`).
fn portable(mut spec: Document) -> Document {
    spec.remove("ns");
    spec
}

/// Copies every collection of `from` into `to`, with its indexes : the documents in their natural order (the order
/// of the collection is kept), a batch at a time, then the indexes (as `mongorestore` makes them). `progress` is told
/// after each batch.
///
/// # Errors
///
/// A collection the target holds documents of (without [`CopyOptions::replace`]) ; an index the target can not make ;
/// what either store says.
pub async fn copy(
    from: &Store,
    to: &Store,
    options: &CopyOptions,
    progress: &mut (dyn FnMut(&Progress) + Send),
) -> Result<Vec<Copied>> {
    let batch_size = options.batch.max(1);
    let mut done = Vec::new();
    let names = names_of(from, &options.only, &options.skip).await?;
    if options.replace {
        // What the target holds of before and the source does not : dropped, the copy is the source and nothing else.
        for name in names_of(to, &options.only, &options.skip).await? {
            if !names.contains(&name) {
                to.collection::<Document>(&name).drop().await?;
            }
        }
    }
    for name in names {
        let source = from.collection::<Document>(&name);
        let target = to.collection::<Document>(&name);
        if target.estimated_document_count().await? > 0 {
            if !options.replace {
                return Err(Error::store(format!(
                    "The target already holds documents of '{name}' : a copy never mixes two sets of data (empty it, or copy with --replace)."
                )));
            }
            target.drop().await?;
        }
        to.create_collection(&name).await?;
        let total = source.estimated_document_count().await?;
        let mut state = Progress { collection: name.clone(), copied: 0, total };
        progress(&state);
        let mut cursor = source.find(doc! {}).await?;
        let mut batch = Vec::with_capacity(batch_size);
        loop {
            let next = cursor.try_next().await?;
            let end = next.is_none();
            if let Some(document) = next {
                batch.push(document);
            }
            if batch.len() >= batch_size || (end && !batch.is_empty()) {
                let count = u64::try_from(batch.len()).unwrap_or(0);
                target.insert_many(std::mem::take(&mut batch)).await?;
                state.copied += count;
                progress(&state);
            }
            if end {
                break;
            }
        }
        let mut indexes = 0;
        for spec in source.list_indexes().await? {
            if spec.get_str("name").ok() == Some("_id_") {
                continue;
            }
            let label = spec.get_str("name").unwrap_or_default().to_owned();
            to.execute(Operation::CreateIndexes { collection: name.clone(), indexes: vec![portable(spec)] })
                .await
                .map_err(|error| {
                    Error::store(format!("The index '{label}' of '{name}' can not be made on the target : {error}"))
                })?;
            indexes += 1;
        }
        done.push(Copied { collection: name, documents: state.copied, indexes });
    }
    Ok(done)
}

/// What a store holds of a collection : its count, a SHA-256 of its documents in the order of `_id`, its indexes.
///
/// # Errors
///
/// What the store says.
pub async fn summary(store: &Store, collection: &str) -> Result<Summary> {
    let source = store.collection::<Document>(collection);
    let mut cursor = source.find(doc! {}).sort(doc! { "_id": 1 }).await?;
    let mut hasher = sha2::Sha256::new();
    let mut count = 0_u64;
    while let Some(document) = cursor.try_next().await? {
        let bytes =
            document.to_vec().map_err(|error| Error::store(format!("a document can not be written : {error}")))?;
        hasher.update(&bytes);
        count += 1;
    }
    let mut indexes: Vec<String> = source.list_indexes().await?.iter().map(index_text).collect();
    indexes.sort();
    Ok(Summary { count, sha256: hex::encode(hasher.finalize()), indexes })
}

/// An index as two stores are compared on it : what decides what it holds, not how a server writes it.
fn index_text(spec: &Document) -> String {
    let option = |name: &str| spec.get(name).map_or_else(String::new, |value| format!(" {name}={value}"));
    let flag = |name: &str| if spec.get_bool(name).unwrap_or(false) { format!(" {name}") } else { String::new() };
    let key = spec.get_document("key").map_or_else(
        |_| String::new(),
        |key| {
            key.iter()
                .map(|(field, direction)| format!("{field}:{}", direction_of(direction)))
                .collect::<Vec<_>>()
                .join(",")
        },
    );
    format!(
        "{} ({key}){}{}{}{}",
        spec.get_str("name").unwrap_or_default(),
        flag("unique"),
        flag("sparse"),
        option("partialFilterExpression"),
        option("expireAfterSeconds")
    )
}

/// `1` or `-1`, whatever number type wrote it.
fn direction_of(value: &Bson) -> String {
    match value {
        Bson::Int32(number) => number.signum().to_string(),
        Bson::Int64(number) => number.signum().to_string(),
        Bson::Double(number) if *number < 0.0 => "-1".to_owned(),
        Bson::Double(_) => "1".to_owned(),
        other => other.to_string(),
    }
}

/// Compares two stores, collection by collection (every collection of either one).
///
/// # Errors
///
/// What either store says.
pub async fn verify(from: &Store, to: &Store, only: &[String], skip: &[String]) -> Result<Vec<Compared>> {
    let mut names = names_of(from, only, skip).await?;
    for name in names_of(to, only, skip).await? {
        if !names.contains(&name) {
            names.push(name);
        }
    }
    names.sort();
    let (in_from, in_to) = (from.list_collection_names().await?, to.list_collection_names().await?);
    let mut compared = Vec::with_capacity(names.len());
    for name in names {
        let from_summary = if in_from.contains(&name) { Some(summary(from, &name).await?) } else { None };
        let to_summary = if in_to.contains(&name) { Some(summary(to, &name).await?) } else { None };
        compared.push(Compared { collection: name, from: from_summary, to: to_summary });
    }
    Ok(compared)
}

#[cfg(all(test, feature = "sqlite"))]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::StoreOptions;

    async fn embedded() -> Store {
        Store::open("sqlite::memory:", &StoreOptions { create: true, ..StoreOptions::default() })
            .await
            .expect("a store")
    }

    #[tokio::test]
    async fn a_copy_holds_the_same_documents_in_the_same_order_and_the_same_indexes() {
        let (from, to) = (embedded().await, embedded().await);
        let users = from.collection::<Document>("am_users");
        users
            .insert_many((0..2_345).map(|n| doc! { "_id": 2_345 - n, "email": format!("u{n}@x"), "n": n }))
            .await
            .expect("inserted");
        users
            .create_index(
                crate::IndexModel::builder()
                    .keys(doc! { "email": 1 })
                    .options(
                        crate::options::IndexOptions::builder()
                            .unique(true)
                            .name("email_users_index_1".to_owned())
                            .build(),
                    )
                    .build(),
            )
            .await
            .expect("an index");
        from.create_collection("am_empty").await.expect("made");
        from.collection::<Document>("am_logs").insert_one(doc! { "at": 1 }).await.expect("inserted");
        let mut seen = Vec::new();
        let copied = copy(
            &from,
            &to,
            &CopyOptions { skip: vec!["am_logs".into()], ..CopyOptions::default() },
            &mut |progress| {
                seen.push(progress.clone());
            },
        )
        .await
        .expect("copied");
        assert_eq!(
            copied,
            vec![
                Copied { collection: "am_empty".into(), documents: 0, indexes: 0 },
                Copied { collection: "am_users".into(), documents: 2_345, indexes: 1 },
            ]
        );
        assert_eq!(seen.last().map(|progress| progress.copied), Some(2_345));
        assert!(seen.iter().any(|progress| progress.copied == 1_000), "told after each batch");
        // The natural order is kept : the first document inserted is the first read.
        let first = to.collection::<Document>("am_users").find_one(doc! {}).await.expect("read").expect("found");
        assert_eq!(first.get_i32("n").ok(), Some(0));
        let compared = verify(&from, &to, &[], &["am_logs".into()]).await.expect("compared");
        assert_eq!(compared.len(), 2);
        assert!(compared.iter().all(Compared::same), "{compared:?}");
        let users = compared.iter().find(|compared| compared.collection == "am_users").expect("am_users");
        assert_eq!(users.from.as_ref().map(|summary| summary.count), Some(2_345));
        assert!(users.from.as_ref().is_some_and(|summary| {
            summary.indexes.iter().any(|index| index.starts_with("email_users_index_1 (email:1) unique"))
        }));
        // A second copy refuses to mix ; with replace it empties first, and drops what only the target has.
        assert!(copy(&from, &to, &CopyOptions::default(), &mut |_| {}).await.is_err());
        to.collection::<Document>("am_stale").insert_one(doc! { "old": true }).await.expect("inserted");
        to.collection::<Document>("am_kept_out").insert_one(doc! { "old": true }).await.expect("inserted");
        let replace = CopyOptions { replace: true, skip: vec!["am_kept_out".into()], ..CopyOptions::default() };
        copy(&from, &to, &replace, &mut |_| {}).await.expect("copied again");
        let names = to.list_collection_names().await.expect("listed");
        assert!(!names.contains(&"am_stale".to_owned()), "{names:?}");
        assert!(names.contains(&"am_kept_out".to_owned()), "what the copy leaves out stays : {names:?}");
        to.collection::<Document>("am_kept_out").drop().await.expect("dropped");
        assert!(verify(&from, &to, &[], &[]).await.expect("compared").iter().all(Compared::same));
        // A change on one side is seen.
        to.collection::<Document>("am_users")
            .update_one(doc! { "_id": 5 }, doc! { "$set": { "n": -1 } })
            .await
            .expect("changed");
        let compared = verify(&from, &to, &[], &[]).await.expect("compared");
        let users = compared.iter().find(|compared| compared.collection == "am_users").expect("am_users");
        assert!(!users.same());
        assert_eq!(users.from.as_ref().map(|summary| summary.count), users.to.as_ref().map(|summary| summary.count));
        from.close().await;
        to.close().await;
    }

    #[tokio::test]
    async fn a_collection_of_one_store_only_is_told() {
        let (from, to) = (embedded().await, embedded().await);
        from.collection::<Document>("only_here").insert_one(doc! { "a": 1 }).await.expect("inserted");
        let compared = verify(&from, &to, &[], &[]).await.expect("compared");
        assert_eq!(compared.len(), 1);
        assert!(compared[0].to.is_none() && !compared[0].same());
        from.close().await;
        to.close().await;
    }

    #[test]
    fn an_index_is_compared_on_what_decides_what_it_holds() {
        let mongodb = doc! { "v": 2, "key": { "a": 1, "b": -1.0 }, "name": "a_b", "unique": true, "ns": "db.c" };
        let embedded = doc! { "v": 2, "key": { "a": 1_i64, "b": -1 }, "name": "a_b", "unique": true };
        assert_eq!(index_text(&mongodb), index_text(&embedded));
        assert_eq!(portable(mongodb).get("ns"), None);
        let ttl = doc! { "key": { "at": 1 }, "name": "at_1", "expireAfterSeconds": 0 };
        assert_eq!(index_text(&ttl), "at_1 (at:1) expireAfterSeconds=0");
    }
}
