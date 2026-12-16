//! One suite on every store : the embedded store always, MongoDB too when `AM_TEST_MONGODB_STORE` names one
//! (`mongodb://127.0.0.1:27117/?directConnection=true`, a replica set for the transactions).
//!
//! Each case runs on each store and their answers are compared, errors included (code and text) : the embedded store
//! must answer as MongoDB does. Without MongoDB, the cases still run on the embedded store, with the answers written
//! here.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::too_many_lines, missing_docs)]

use std::fmt::Debug;
use std::future::Future;
use std::time::Duration;

use am_internal_db::options::{IndexOptions, ReturnDocument};
use am_internal_db::{IndexModel, Store, StoreOptions};
use bson::{Bson, Document, doc};
use futures_util::TryStreamExt as _;

/// The stores of a case : the embedded one first.
struct Stores {
    database: String,
    all: Vec<Store>,
}

impl Stores {
    async fn new(case: &str) -> Self {
        let database = format!("am_conformance_{case}_{}", std::process::id());
        let options = StoreOptions { database: Some(database.clone()), create: true, ..StoreOptions::default() };
        let mut all = vec![Store::open("sqlite::memory:", &options).await.expect("an embedded store")];
        if let Ok(url) = std::env::var("AM_TEST_MONGODB_STORE")
            && !url.trim().is_empty()
        {
            let url = with_database(url.trim(), &database);
            let mongo = Store::open(&url, &options).await.expect("a MongoDB store");
            mongo.drop().await.expect("an empty MongoDB database");
            all.push(mongo);
        }
        Self { database, all }
    }

    fn has_mongo(&self) -> bool {
        self.all.len() > 1
    }

    /// Runs work on each store and checks they answer the same : the answer of the embedded store.
    async fn same<T, F, Fut>(&self, what: &str, work: F) -> String
    where
        T: Debug,
        F: Fn(Store) -> Fut,
        Fut: Future<Output = am_internal_db::Result<T>>,
    {
        let mut answers = Vec::new();
        for store in &self.all {
            answers.push(outcome(work(store.clone()).await, &self.database));
        }
        if let [embedded, mongo] = answers.as_slice() {
            assert_eq!(embedded, mongo, "{what} : the embedded store (left) and MongoDB (right) answer differently");
        }
        answers.swap_remove(0)
    }

    async fn end(self) {
        for store in &self.all {
            if store.kind() == am_internal_db::Kind::MongoDb {
                let _ = store.drop().await;
            }
            store.close().await;
        }
    }
}

/// A MongoDB URL with the database of the case.
fn with_database(url: &str, database: &str) -> String {
    let (base, query) = url.split_once('?').map_or((url, None), |(base, query)| (base, Some(query)));
    let (scheme, rest) = base.split_once("://").expect("a URL");
    let host = rest.split_once('/').map_or(rest, |(host, _)| host);
    match query {
        Some(query) => format!("{scheme}://{host}/{database}?{query}"),
        None => format!("{scheme}://{host}/{database}"),
    }
}

/// An answer as text : the value, or the code and the text of the error.
fn outcome<T: Debug>(result: am_internal_db::Result<T>, database: &str) -> String {
    match result {
        Ok(value) => format!("{value:?}"),
        Err(error) => format!("Err({:?}, {})", error.code(), error.message().replace(database, "DB")),
    }
}

async fn all(
    cursor: am_internal_db::Result<am_internal_db::Cursor<Document>>,
) -> am_internal_db::Result<Vec<Document>> {
    cursor?.try_collect().await
}

/// The documents in the order of `_id` : for reads whose order is not fixed.
async fn by_id(
    cursor: am_internal_db::Result<am_internal_db::Cursor<Document>>,
) -> am_internal_db::Result<Vec<Document>> {
    let mut documents = all(cursor).await?;
    documents.sort_by(|left, right| {
        am_docdb::compare(left.get("_id").unwrap_or(&Bson::Null), right.get("_id").unwrap_or(&Bson::Null))
    });
    Ok(documents)
}

/// A document with its fields in the order of their names, at every level.
fn fields_by_name(document: &Document) -> Document {
    let mut names: Vec<&String> = document.keys().collect();
    names.sort();
    names
        .into_iter()
        .map(|name| {
            let value = match &document[name] {
                Bson::Document(inner) => Bson::Document(fields_by_name(inner)),
                other => other.clone(),
            };
            (name.clone(), value)
        })
        .collect()
}

fn index(keys: Document, options: Option<IndexOptions>) -> IndexModel {
    IndexModel::builder().keys(keys).options(options).build()
}

#[tokio::test]
async fn documents_are_inserted_updated_and_deleted_as_mongodb_does() {
    let stores = Stores::new("crud").await;
    let answer = stores
        .same("insert one with an _id", |store| async move {
            store.collection::<Document>("c").insert_one(doc! { "b": 1, "_id": 5 }).await
        })
        .await;
    assert_eq!(answer, "InsertOneResult { inserted_id: Int32(5) }");
    let answer = stores
        .same("the _id goes first", |store| async move {
            store.collection::<Document>("c").find_one(doc! { "_id": 5 }).await
        })
        .await;
    assert_eq!(answer, r#"Some(Document({"_id": Int32(5), "b": Int32(1)}))"#);
    let answer = stores
        .same("a duplicate _id", |store| async move {
            store.collection::<Document>("c").insert_one(doc! { "_id": 5 }).await
        })
        .await;
    assert!(
        answer.starts_with(
            "Err(Some(11000), E11000 duplicate key error collection: DB.c index: _id_ dup key: { _id: 5 })"
        ),
        "{answer}"
    );
    stores
        .same("an _id made when there is none", |store| async move {
            let id = store.collection::<Document>("c").insert_one(doc! { "x": "made" }).await?.inserted_id;
            let found = store.collection::<Document>("c").find_one(doc! { "x": "made" }).await?.expect("found");
            assert!(matches!(id, Bson::ObjectId(_)));
            assert_eq!(found.keys().next().map(String::as_str), Some("_id"));
            assert_eq!(found.get("_id"), Some(&id));
            Ok(())
        })
        .await;
    stores
        .same("an ordered insert_many stops at the duplicate", |store| async move {
            let error = store
                .collection::<Document>("m")
                .insert_many([doc! { "_id": 1 }, doc! { "_id": 2 }, doc! { "_id": 1 }, doc! { "_id": 3 }])
                .await
                .expect_err("a duplicate");
            Ok((error.code(), store.collection::<Document>("m").count_documents(doc! {}).await?))
        })
        .await;
    stores
        .same("an unordered insert_many goes on after the duplicate", |store| async move {
            let error = store
                .collection::<Document>("u")
                .insert_many([doc! { "_id": 1 }, doc! { "_id": 2 }, doc! { "_id": 1 }, doc! { "_id": 3 }])
                .ordered(false)
                .await
                .expect_err("a duplicate");
            Ok((error.code(), store.collection::<Document>("u").count_documents(doc! {}).await?))
        })
        .await;
    stores
        .same("operators of an update", |store| async move {
            let c = store.collection::<Document>("ops");
            c.insert_many([doc! { "_id": 1, "n": 1, "tags": ["a"], "name": "x" }, doc! { "_id": 2, "n": 5 }]).await?;
            let one = c.update_one(doc! { "_id": 1 }, doc! { "$inc": { "n": 2 }, "$push": { "tags": "b" }, "$unset": { "name": "" }, "$set": { "z.y": true } }).await?;
            let many = c.update_many(doc! {}, doc! { "$mul": { "n": 10 } }).await?;
            let same = c.update_one(doc! { "_id": 2 }, doc! { "$set": { "n": 50 } }).await?;
            let none = c.update_one(doc! { "_id": 9 }, doc! { "$set": { "n": 1 } }).await?;
            let documents = all(c.find(doc! {}).sort(doc! { "_id": 1 }).await).await?;
            Ok((one, many, same, none, documents))
        })
        .await;
    stores
        .same("an upsert seeds the document from the filter", |store| async move {
            let c = store.collection::<Document>("up");
            let result = c
                .update_one(
                    doc! { "_id": 7, "a": 1, "b": { "$gt": 2 }, "c.d": "e" },
                    doc! { "$set": { "x": 1 }, "$setOnInsert": { "new": true } },
                )
                .upsert(true)
                .await?;
            let replaced = c.replace_one(doc! { "_id": 8 }, doc! { "whole": "new" }).upsert(true).await?;
            // MongoDB seeds the fields of the filter in the order of a hash map of its process : compared by name.
            let documents: Vec<Document> =
                all(c.find(doc! {}).sort(doc! { "_id": 1 }).await).await?.iter().map(fields_by_name).collect();
            Ok((result, replaced, documents))
        })
        .await;
    stores
        .same("an update by a pipeline", |store| async move {
            let c = store.collection::<Document>("pipe");
            c.insert_many([doc! { "_id": 1, "a": 2, "b": 3 }, doc! { "_id": 2, "a": 10, "b": -1 }]).await?;
            let result = c
                .update_many(
                    doc! {},
                    vec![doc! { "$set": { "total": { "$add": ["$a", "$b"] } } }, doc! { "$unset": "b" }],
                )
                .await?;
            Ok((result, all(c.find(doc! {}).sort(doc! { "_id": 1 }).await).await?))
        })
        .await;
    stores
        .same("find_one_and_… with sort, projection and upsert", |store| async move {
            let c = store.collection::<Document>("fam");
            c.insert_many([
                doc! { "_id": 1, "q": 3, "v": "a" },
                doc! { "_id": 2, "q": 1, "v": "b" },
                doc! { "_id": 3, "q": 2, "v": "c" },
            ])
            .await?;
            let before = c.find_one_and_update(doc! {}, doc! { "$inc": { "q": 100 } }).sort(doc! { "q": 1 }).await?;
            let after = c
                .find_one_and_update(doc! { "q": { "$lt": 100 } }, doc! { "$set": { "v": "z" } })
                .sort(doc! { "q": -1 })
                .projection(doc! { "v": 1 })
                .return_document(ReturnDocument::After)
                .await?;
            let upserted = c
                .find_one_and_update(doc! { "_id": 9 }, doc! { "$set": { "q": 9 } })
                .upsert(true)
                .return_document(ReturnDocument::After)
                .await?;
            let replaced = c
                .find_one_and_replace(doc! { "_id": 2 }, doc! { "r": 1 })
                .return_document(ReturnDocument::After)
                .await?;
            let deleted = c.find_one_and_delete(doc! {}).sort(doc! { "q": -1 }).await?;
            let missing = c.find_one_and_delete(doc! { "_id": 404 }).await?;
            Ok((
                before,
                after,
                upserted,
                replaced,
                deleted,
                missing,
                all(c.find(doc! {}).sort(doc! { "_id": 1 }).await).await?,
            ))
        })
        .await;
    stores
        .same("deletes", |store| async move {
            let c = store.collection::<Document>("del");
            c.insert_many((0..10).map(|n| doc! { "_id": n, "even": n % 2 == 0 })).await?;
            let one = c.delete_one(doc! { "even": true }).await?;
            let many = c.delete_many(doc! { "even": true }).await?;
            let none = c.delete_many(doc! { "nothing": 1 }).await?;
            Ok((one, many, none, c.count_documents(doc! {}).await?))
        })
        .await;
    stores
        .same("errors of updates", |store| async move {
            let c = store.collection::<Document>("err");
            c.insert_one(doc! { "_id": 1, "name": "x", "list": [1, 2] }).await?;
            let mut answers = Vec::new();
            for update in [
                doc! { "$inc": { "name": 1 } },
                doc! { "$push": { "name": 1 } },
                doc! { "$set": { "_id": 2 } },
                doc! { "$set": { "name.first": 1 } },
                doc! { "$bad": { "a": 1 } },
                doc! { "$set": { "a": 1 }, "$unset": { "a": "" } },
                doc! {},
            ] {
                answers.push(outcome(c.update_one(doc! { "_id": 1 }, update).await, "DB"));
            }
            answers.push(outcome(c.find_one(doc! { "$bad": 1 }).await, "DB"));
            answers.push(outcome(c.find_one(doc! { "a": { "$regex": "(" } }).await, "DB"));
            Ok(answers)
        })
        .await;
    stores
        .same("the positional operator", |store| async move {
            let c = store.collection::<Document>("pos");
            c.insert_many([
                doc! { "_id": 1, "mfa": { "codes": [
                    { "hash": "a", "used": true },
                    { "hash": "b", "used": false },
                    { "hash": "b", "used": false },
                ] }, "l": [3, 5, 7] },
                doc! { "_id": 2, "l": [{ "x": 1, "t": [] }, { "x": 2, "t": [] }] },
            ])
            .await?;
            // A recovery code spent once : the first unused element the query matched.
            let spend = || doc! { "$set": { "mfa.codes.$.used": true, "mfa.codes.$.usedAt": 7 } };
            let unused = || doc! { "_id": 1, "mfa.codes": { "$elemMatch": { "hash": "b", "used": { "$ne": true } } } };
            let mut answers = vec![
                outcome(c.update_one(unused(), spend()).await, "DB"),
                outcome(c.update_one(unused(), spend()).await, "DB"),
                outcome(c.update_one(unused(), spend()).await, "DB"),
                outcome(c.update_one(doc! { "_id": 1, "l": { "$gt": 4 } }, doc! { "$inc": { "l.$": 10 } }).await, "DB"),
                outcome(c.update_one(doc! { "_id": 2, "l.x": 2 }, doc! { "$push": { "l.$.t": "p" } }).await, "DB"),
                outcome(
                    c.find_one_and_update(doc! { "l.x": 1 }, doc! { "$set": { "l.$.seen": true } })
                        .return_document(ReturnDocument::After)
                        .await,
                    "DB",
                ),
            ];
            // No element for the operator : the query names no list, or no element, or the document is inserted.
            for (filter, update) in [
                (doc! { "_id": 1 }, doc! { "$set": { "l.$": 0 } }),
                (doc! { "_id": 1, "l": { "$ne": 4 } }, doc! { "$set": { "l.$": 0 } }),
                (doc! { "_id": 2 }, doc! { "$set": { "missing.$.x": 1 } }),
                (doc! { "_id": 1 }, doc! { "$set": { "a.$.b.$": 1 } }),
                (doc! { "_id": 1 }, doc! { "$set": { "$.a": 1 } }),
                (doc! { "_id": 1 }, doc! { "$rename": { "l.$": "m" } }),
                (doc! { "_id": 1 }, doc! { "$rename": { "m": "l.$" } }),
            ] {
                answers.push(outcome(c.update_one(filter, update).await, "DB"));
            }
            answers.push(outcome(
                c.update_one(doc! { "_id": 3, "l": 5 }, doc! { "$set": { "l.$": 6 } }).upsert(true).await,
                "DB",
            ));
            answers.push(format!("{:?}", all(c.find(doc! {}).sort(doc! { "_id": 1 }).await).await?));
            Ok(answers)
        })
        .await;
    stores
        .same("the checks of the driver", |store| async move {
            let c = store.collection::<Document>("checks");
            let big = "x".repeat(16 * 1024 * 1024);
            Ok(vec![
                outcome(c.update_one(doc! {}, doc! { "plain": 1 }).await, "DB"),
                outcome(c.update_many(doc! {}, doc! {}).await, "DB"),
                outcome(c.find_one_and_update(doc! {}, doc! { "plain": 1 }).await, "DB"),
                outcome(c.replace_one(doc! {}, doc! { "$set": { "a": 1 } }).await, "DB"),
                outcome(c.insert_many(Vec::<Document>::new()).await, "DB"),
                outcome(c.insert_one(doc! { "big": big }).await, "DB"),
                outcome(c.drop_index("*").await, "DB"),
                outcome(c.count_documents(doc! {}).await, "DB"),
            ])
        })
        .await;
    stores.end().await;
}

/// Fifty documents in a shuffled order, with lists and nested documents.
fn fifty() -> Vec<Document> {
    let mut documents: Vec<Document> = (0..50)
        .map(|i: i32| {
            let tags: Vec<Bson> = ["a", "b", "c", "d"].iter().take(usize::try_from(i % 4).unwrap_or(0)).map(|tag| Bson::String((*tag).to_owned())).collect();
            let mut document = doc! { "_id": i, "n": i % 7, "s": format!("s{}", i % 5), "tags": tags, "nested": { "x": i, "y": [i % 3, i % 2] } };
            if i % 6 == 0 {
                document.remove("s");
            }
            if i % 10 == 3 {
                document.insert("n", Bson::Null);
            }
            if i % 11 == 4 {
                document.insert("n", f64::from(i) / 4.0);
            }
            document
        })
        .collect();
    // The order of the inserts : the natural order of the collection.
    documents.sort_by_key(|document| (document.get_i32("_id").unwrap_or(0) * 37) % 50);
    documents
}

const FILTERS: &[&str] = &[
    "{}",
    r#"{"n": 3}"#,
    r#"{"n": {"$in": [1, 2, null]}}"#,
    r#"{"n": {"$gte": 2, "$lt": 5}}"#,
    r#"{"n": {"$ne": 3}}"#,
    r#"{"n": {"$exists": false}}"#,
    r#"{"n": null}"#,
    r#"{"tags": "b"}"#,
    r#"{"tags": {"$all": ["a", "c"]}}"#,
    r#"{"tags": {"$size": 2}}"#,
    r#"{"tags": []}"#,
    r#"{"s": {"$regex": "^s[12]"}}"#,
    r#"{"s": {"$gt": "s2"}}"#,
    r#"{"$or": [{"n": 1}, {"s": "s4"}]}"#,
    r#"{"$and": [{"n": {"$gt": 1}}, {"n": {"$lt": 4}}], "tags": {"$exists": true}}"#,
    r#"{"nested.x": {"$gte": 10, "$lt": 20}}"#,
    r#"{"nested.y": 1}"#,
    r#"{"nested.y.0": 2}"#,
    r#"{"nested": {"$elemMatch": {"x": 1}}}"#,
    r#"{"nested.y": {"$elemMatch": {"$gt": 0, "$lt": 2}}}"#,
    r#"{"_id": {"$in": [1, 5, 49, 100]}}"#,
    r#"{"_id": {"$gt": 40}}"#,
    r#"{"$expr": {"$gt": ["$nested.x", "$n"]}}"#,
    r#"{"n": {"$type": "double"}}"#,
    r#"{"n": {"$mod": [3, 1]}}"#,
    r#"{"$nor": [{"n": {"$lt": 3}}, {"s": "s0"}]}"#,
];

fn filter(text: &str) -> Document {
    let value: serde_json::Value = serde_json::from_str(text).expect("a filter");
    bson::serialize_to_document(&value).expect("a document")
}

#[tokio::test]
async fn reads_answer_as_mongodb_with_and_without_indexes() {
    let stores = Stores::new("reads").await;
    stores
        .same(
            "the fifty",
            |store| async move { store.collection::<Document>("r").insert_many(fifty()).await.map(|_| ()) },
        )
        .await;
    stores
        .same(
            "the natural order",
            |store| async move { all(store.collection::<Document>("r").find(doc! {}).await).await },
        )
        .await;
    for indexed in [false, true] {
        if indexed {
            stores
                .same("indexes", |store| async move {
                    let c = store.collection::<Document>("r");
                    c.create_indexes([
                        index(doc! { "n": 1 }, None),
                        index(doc! { "s": -1 }, None),
                        index(doc! { "tags": 1 }, None),
                        index(doc! { "n": 1, "s": -1 }, None),
                        index(doc! { "nested.x": 1 }, None),
                        index(doc! { "nested.y": 1 }, None),
                    ])
                    .await
                    .map(|result| result.index_names)
                })
                .await;
        }
        for text in FILTERS {
            let what = format!("{text} (indexes : {indexed})");
            stores
                .same(
                    &what,
                    |store| async move { by_id(store.collection::<Document>("r").find(filter(text)).await).await },
                )
                .await;
            stores
                .same(&what, |store| async move {
                    all(store
                        .collection::<Document>("r")
                        .find(filter(text))
                        .sort(doc! { "n": 1, "_id": -1 })
                        .skip(2)
                        .limit(7)
                        .await)
                    .await
                })
                .await;
            stores
                .same(&what, |store| async move {
                    all(store
                        .collection::<Document>("r")
                        .find(filter(text))
                        .sort(doc! { "s": -1, "nested.x": 1 })
                        .limit(-5)
                        .projection(doc! { "s": 1, "nested.x": 1, "_id": 0 })
                        .await)
                    .await
                })
                .await;
            stores
                .same(
                    &what,
                    |store| async move { store.collection::<Document>("r").count_documents(filter(text)).await },
                )
                .await;
            stores
                .same(&what, |store| async move {
                    store.collection::<Document>("r").count_documents(filter(text)).skip(3).limit(4).await
                })
                .await;
        }
        // With an index, MongoDB may answer a distinct from the keys of the index (a DISTINCT_SCAN) : a document
        // without the field gives null, an empty list undefined. Without, from the documents : neither.
        let fields: &[&str] = if indexed {
            &["n", "nested.x", "nested"]
        } else {
            &["n", "s", "tags", "nested.x", "nested.y", "nested", "missing"]
        };
        for field in fields.iter().copied() {
            stores
                .same(&format!("distinct {field}"), |store| async move {
                    store.collection::<Document>("r").distinct(field, doc! { "n": { "$ne": 2 } }).await
                })
                .await;
        }
        stores
            .same("sorts by lists", |store| async move {
                all(store.collection::<Document>("r").find(doc! {}).sort(doc! { "tags": 1, "_id": 1 }).await).await
            })
            .await;
        stores
            .same("sorts by lists, down", |store| async move {
                all(store.collection::<Document>("r").find(doc! {}).sort(doc! { "nested.y": -1, "_id": 1 }).await).await
            })
            .await;
        stores
            .same("projections of _id", |store| async move {
                let c = store.collection::<Document>("r");
                Ok((
                    all(c
                        .find(doc! { "_id": { "$lt": 3 } })
                        .sort(doc! { "_id": 1 })
                        .projection(doc! { "_id": 1 })
                        .await)
                    .await?,
                    all(c
                        .find(doc! { "_id": { "$lt": 3 } })
                        .sort(doc! { "_id": 1 })
                        .projection(doc! { "_id": 1, "nested": 0 })
                        .await)
                    .await?,
                    all(c
                        .find(doc! { "_id": { "$lt": 3 } })
                        .sort(doc! { "_id": 1 })
                        .projection(doc! { "_id": 0 })
                        .await)
                    .await?,
                    all(c
                        .aggregate([
                            doc! { "$match": { "_id": { "$lt": 3 } } },
                            doc! { "$sort": { "_id": 1 } },
                            doc! { "$project": { "_id": 1 } },
                        ])
                        .await)
                    .await?,
                ))
            })
            .await;
        stores
            .same("$natural", |store| async move {
                all(store
                    .collection::<Document>("r")
                    .find(doc! { "n": { "$gt": 2 } })
                    .sort(doc! { "$natural": -1 })
                    .await)
                .await
            })
            .await;
    }
    stores
        .same(
            "estimated count",
            |store| async move { store.collection::<Document>("r").estimated_document_count().await },
        )
        .await;
    stores
        .same("a collection which is not there", |store| async move {
            let c = store.collection::<Document>("nothing");
            Ok((
                all(c.find(doc! {}).await).await?,
                c.count_documents(doc! {}).await?,
                c.distinct("a", doc! {}).await?,
                c.delete_many(doc! {}).await?,
                c.update_many(doc! {}, doc! { "$set": { "a": 1 } }).await?,
            ))
        })
        .await;
    stores.end().await;
}

#[tokio::test]
async fn pipelines_answer_as_mongodb() {
    let stores = Stores::new("pipelines").await;
    stores
        .same("seed", |store| async move {
            store.collection::<Document>("orders").insert_many(fifty()).await?;
            store
                .collection::<Document>("names")
                .insert_many((0..7).map(|n| doc! { "_id": format!("n{n}"), "n": n, "label": format!("label {n}") }))
                .await
                .map(|_| ())
        })
        .await;
    let pipelines: Vec<Vec<Document>> = vec![
        vec![
            doc! { "$match": { "n": { "$gte": 2 } } },
            doc! { "$group": { "_id": "$n", "count": { "$sum": 1 }, "xs": { "$push": "$nested.x" } } },
            doc! { "$sort": { "_id": 1 } },
        ],
        vec![
            doc! { "$unwind": "$tags" },
            doc! { "$group": { "_id": "$tags", "total": { "$sum": "$nested.x" }, "avg": { "$avg": "$nested.x" } } },
            doc! { "$sort": { "total": -1 } },
        ],
        vec![
            doc! { "$match": { "_id": { "$lt": 10 } } },
            doc! { "$lookup": { "from": "names", "localField": "n", "foreignField": "n", "as": "names" } },
            doc! { "$sort": { "_id": 1 } },
        ],
        vec![
            doc! { "$project": { "double": { "$multiply": ["$nested.x", 2] }, "s": 1 } },
            doc! { "$sort": { "double": -1 } },
            doc! { "$skip": 5 },
            doc! { "$limit": 5 },
        ],
        vec![doc! { "$match": { "s": { "$exists": true } } }, doc! { "$count": "with s" }],
        vec![
            doc! { "$addFields": { "first": { "$arrayElemAt": ["$tags", 0] } } },
            doc! { "$match": { "first": "a" } },
            doc! { "$sort": { "_id": 1 } },
            doc! { "$project": { "first": 1 } },
        ],
        vec![
            doc! { "$sort": { "s": 1, "_id": 1 } },
            doc! { "$group": { "_id": "$s", "first": { "$first": "$_id" }, "last": { "$last": "$_id" } } },
            doc! { "$sort": { "_id": 1 } },
        ],
        vec![
            doc! { "$facet": { "small": [{ "$match": { "_id": { "$lt": 3 } } }, { "$sort": { "_id": 1 } }], "count": [{ "$count": "all" }] } },
        ],
        vec![doc! { "$bad": {} }],
    ];
    for pipeline in pipelines {
        let what = format!("{pipeline:?}");
        stores
            .same(&what, |store| {
                let pipeline = pipeline.clone();
                async move { all(store.collection::<Document>("orders").aggregate(pipeline).await).await }
            })
            .await;
    }
    stores.end().await;
}

#[tokio::test]
async fn indexes_are_made_listed_and_dropped_as_mongodb_does() {
    let stores = Stores::new("indexes").await;
    let answer = stores
        .same("made", |store| async move {
            let c = store.collection::<Document>("i");
            c.create_index(index(doc! { "email": 1 }, Some(IndexOptions::builder().unique(true).build()))).await?;
            c.create_index(index(doc! { "user": 1, "createdAt": -1 }, None)).await?;
            c.create_index(index(
                doc! { "expireAt": 1 },
                Some(IndexOptions::builder().expire_after(Duration::from_secs(0)).build()),
            ))
            .await?;
            c.create_index(index(
                doc! { "name": 1, "owner": 1 },
                Some(
                    IndexOptions::builder()
                        .unique(true)
                        .partial_filter_expression(doc! { "name": { "$exists": true } })
                        .build(),
                ),
            ))
            .await?;
            c.create_index(index(
                doc! { "code": 1 },
                Some(IndexOptions::builder().unique(true).sparse(true).name("by_code".to_owned()).build()),
            ))
            .await?;
            c.list_indexes()
                .await
                .map(|indexes| indexes.into_iter().map(|index| format!("{index}")).collect::<Vec<_>>())
        })
        .await;
    assert!(answer.contains("by_code"), "{answer}");
    stores
        .same("made again : nothing changes", |store| async move {
            store
                .collection::<Document>("i")
                .create_index(index(doc! { "email": 1 }, Some(IndexOptions::builder().unique(true).build())))
                .await
        })
        .await;
    for (what, model) in [
        (
            "the same name, other keys",
            index(doc! { "other": 1 }, Some(IndexOptions::builder().name("email_1".to_owned()).build())),
        ),
        (
            "the same keys, other options",
            index(doc! { "email": 1 }, Some(IndexOptions::builder().unique(false).build())),
        ),
        (
            "the same keys, another name",
            index(doc! { "email": 1 }, Some(IndexOptions::builder().unique(true).name("again".to_owned()).build())),
        ),
    ] {
        stores
            .same(what, |store| {
                let model = model.clone();
                async move { store.collection::<Document>("i").create_index(model).await }
            })
            .await;
    }
    stores
        .same("unique indexes refuse duplicates", |store| async move {
            let c = store.collection::<Document>("i");
            let mut answers = Vec::new();
            answers.push(outcome(c.insert_one(doc! { "_id": 1, "email": "a@x" }).await, "DB"));
            answers.push(outcome(c.insert_one(doc! { "_id": 2, "email": "a@x" }).await, "DB"));
            answers.push(outcome(c.insert_one(doc! { "_id": 3 }).await, "DB"));
            // A second document without email : null twice.
            answers.push(outcome(c.insert_one(doc! { "_id": 4 }).await, "DB"));
            // Sparse : documents without code never conflict.
            answers.push(outcome(c.insert_one(doc! { "_id": 5, "email": "b@x", "code": "c1" }).await, "DB"));
            answers.push(outcome(c.insert_one(doc! { "_id": 6, "email": "c@x", "code": "c1" }).await, "DB"));
            // Partial : only documents with a name.
            answers.push(outcome(c.insert_one(doc! { "_id": 7, "email": "d@x", "name": "n", "owner": bson::oid::ObjectId::parse_str("65a1b2c3d4e5f60718293a4b").expect("an id") }).await, "DB"));
            answers.push(outcome(c.insert_one(doc! { "_id": 8, "email": "e@x", "name": "n", "owner": bson::oid::ObjectId::parse_str("65a1b2c3d4e5f60718293a4b").expect("an id") }).await, "DB"));
            answers.push(outcome(c.update_one(doc! { "_id": 5 }, doc! { "$set": { "email": "a@x" } }).await, "DB"));
            answers.push(outcome(c.update_many(doc! {}, doc! { "$set": { "email": "same" } }).await, "DB"));
            answers.push(outcome(all(c.find(doc! {}).sort(doc! { "_id": 1 }).await).await, "DB"));
            Ok(answers)
        })
        .await;
    stores
        .same("multikey unique : a document may repeat its own value", |store| async move {
            let c = store.collection::<Document>("mk");
            c.create_index(index(doc! { "tags": 1 }, Some(IndexOptions::builder().unique(true).build()))).await?;
            let mut answers = Vec::new();
            answers.push(outcome(c.insert_one(doc! { "_id": 1, "tags": ["a", "a", "b"] }).await, "DB"));
            answers.push(outcome(c.insert_one(doc! { "_id": 2, "tags": ["c", "b"] }).await, "DB"));
            answers.push(outcome(c.insert_one(doc! { "_id": 3, "tags": [] }).await, "DB"));
            answers.push(outcome(c.insert_one(doc! { "_id": 4, "tags": [] }).await, "DB"));
            Ok(answers)
        })
        .await;
    stores
        .same("a unique index on duplicates is refused", |store| async move {
            let c = store.collection::<Document>("dups");
            c.insert_many([doc! { "a": 1 }, doc! { "a": 1 }]).await?;
            let error = c
                .create_index(index(doc! { "a": 1 }, Some(IndexOptions::builder().unique(true).build())))
                .await
                .expect_err("duplicates");
            Ok((error.code(), c.list_index_names().await?))
        })
        .await;
    stores
        .same("dropped", |store| async move {
            let c = store.collection::<Document>("i");
            let mut answers = Vec::new();
            answers.push(outcome(c.drop_index("by_code").await, "DB"));
            answers.push(outcome(c.drop_index("by_code").await, "DB"));
            answers.push(outcome(c.drop_index("_id_").await, "DB"));
            answers.push(outcome(c.list_index_names().await, "DB"));
            answers.push(outcome(c.drop_indexes().await, "DB"));
            answers.push(outcome(c.list_index_names().await, "DB"));
            answers.push(outcome(store.collection::<Document>("none").list_indexes().await, "DB"));
            answers.push(outcome(store.collection::<Document>("none").drop_index("x_1").await, "DB"));
            Ok(answers)
        })
        .await;
    stores.end().await;
}

#[tokio::test]
async fn transactions_are_all_or_nothing_and_isolated() {
    let stores = Stores::new("transactions").await;
    // The collections of the transactions are made before them, as the engine does.
    for store in &stores.all {
        store.collection::<Document>("t").insert_one(doc! { "_id": 0 }).await.expect("made");
        store.collection::<Document>("other").insert_one(doc! { "_id": 0 }).await.expect("made");
    }
    stores
        .same("a commit stores every write at once", |store| async move {
            let transaction = store.start_transaction().await?;
            let (written, _) = am_internal_db::scoped(&transaction, async {
                store.collection::<Document>("t").insert_one(doc! { "_id": 1 }).await?;
                store
                    .collection::<Document>("other")
                    .update_one(doc! { "_id": 0 }, doc! { "$set": { "seen": true } })
                    .await?;
                // Inside : its own writes.
                let inside = store.collection::<Document>("t").count_documents(doc! {}).await?;
                // Outside (another task) : nothing yet.
                let outside = {
                    let store = store.clone();
                    tokio::spawn(async move { store.collection::<Document>("t").count_documents(doc! {}).await })
                        .await
                        .expect("a task")?
                };
                Ok::<_, am_internal_db::Error>((inside, outside))
            })
            .await;
            let written = written?;
            transaction.commit().await?;
            let after = store.collection::<Document>("t").count_documents(doc! {}).await?;
            Ok((written, after, transaction.written()))
        })
        .await;
    stores
        .same("an abort stores nothing", |store| async move {
            let transaction = store.start_transaction().await?;
            let (result, _) = am_internal_db::scoped(&transaction, async {
                store.collection::<Document>("t").insert_one(doc! { "_id": 2 }).await?;
                store.collection::<Document>("t").delete_one(doc! { "_id": 1 }).await
            })
            .await;
            result?;
            transaction.abort().await?;
            all(store.collection::<Document>("t").find(doc! {}).sort(doc! { "_id": 1 }).await).await
        })
        .await;
    stores
        .same("an error ends the transaction : nothing of it is stored", |store| async move {
            let transaction = store.start_transaction().await?;
            let (result, _) = am_internal_db::scoped(&transaction, async {
                store.collection::<Document>("t").insert_one(doc! { "_id": 3 }).await?;
                let duplicate = store.collection::<Document>("t").insert_one(doc! { "_id": 1 }).await;
                let after = store.collection::<Document>("t").insert_one(doc! { "_id": 4 }).await;
                Ok::<_, am_internal_db::Error>((
                    duplicate.err().and_then(|error| error.code()),
                    after.err().map(|error| (error.code(), error.is_transient())),
                ))
            })
            .await;
            let result = result?;
            let commit = transaction.commit().await.err().and_then(|error| error.code());
            Ok((
                result,
                commit,
                all(store.collection::<Document>("t").find(doc! {}).sort(doc! { "_id": 1 }).await).await?,
            ))
        })
        .await;
    stores
        .same("Store::transaction : the closure is committed", |store| async move {
            let inner = store.clone();
            store
                .transaction(|| {
                    let store = inner.clone();
                    async move {
                        store.collection::<Document>("t").insert_one(doc! { "_id": 10 }).await?;
                        store.collection::<Document>("other").insert_one(doc! { "_id": 10 }).await?;
                        Ok(())
                    }
                })
                .await?;
            Ok((
                store.collection::<Document>("t").count_documents(doc! {}).await?,
                store.collection::<Document>("other").count_documents(doc! {}).await?,
            ))
        })
        .await;
    stores.end().await;
}

#[tokio::test]
async fn collections_and_their_names() {
    let stores = Stores::new("names").await;
    stores
        .same("names", |store| async move {
            for name in ["plain", "weird name.x", "with-dash", "UPPER", "a.b.c"] {
                store.collection::<Document>(name).insert_one(doc! { "name": name }).await?;
            }
            let mut names = store.list_collection_names().await?;
            names.sort();
            let mut found = Vec::new();
            for name in &names {
                found.push(store.collection::<Document>(name).find_one(doc! {}).projection(doc! { "_id": 0 }).await?);
            }
            Ok((names, found))
        })
        .await;
    stores
        .same("made, made again, dropped", |store| async move {
            let mut answers = Vec::new();
            answers.push(outcome(store.create_collection("made").await, "DB"));
            answers.push(outcome(store.create_collection("made").await, "DB"));
            answers.push(outcome(store.collection::<Document>("made").drop().await, "DB"));
            answers.push(outcome(store.collection::<Document>("made").drop().await, "DB"));
            let mut names = store.list_collection_names().await?;
            names.sort();
            answers.push(format!("{names:?}"));
            Ok(answers)
        })
        .await;
    stores.end().await;
}

#[tokio::test]
async fn a_large_collection_is_read_in_batches_in_its_order() {
    let stores = Stores::new("batches").await;
    stores
        .same("2,500 documents", |store| async move {
            let c = store.collection::<Document>("big");
            c.insert_many((0..2_500).map(|n| doc! { "_id": 2_500 - n, "n": n })).await?;
            let documents = all(c.find(doc! {}).await).await?;
            let order_kept =
                documents.iter().enumerate().all(|(at, document)| document.get_i32("n").ok() == i32::try_from(at).ok());
            Ok((documents.len(), order_kept, c.count_documents(doc! { "n": { "$gte": 1_000 } }).await?))
        })
        .await;
    stores.end().await;
}

#[tokio::test]
async fn the_mongodb_store_is_optional() {
    let stores = Stores::new("optional").await;
    // Without AM_TEST_MONGODB_STORE the suite runs on the embedded store alone.
    assert!(!stores.all.is_empty());
    let _ = stores.has_mongo();
    stores.end().await;
}
