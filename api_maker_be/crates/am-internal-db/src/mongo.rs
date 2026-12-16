//! The MongoDB store : every operation is the driver's, as before the door, in the session of the transaction of the
//! task when there is one.

use bson::{Bson, Document, doc};
use futures_util::TryStreamExt as _;

use crate::cursor::Cursor;
use crate::operation::{FindSpec, Modify, Operation, Reply, UpdateModifications};
use crate::transaction::{State, Transaction};
use crate::{Error, Result};

/// The MongoDB store.
#[derive(Debug, Clone)]
pub(crate) struct MongoBackend {
    database: mongodb::Database,
}

/// Runs a builder of the driver, in the session of the transaction when there is one ; an error of it which
/// passes is noted on the transaction.
macro_rules! in_session {
    ($transaction:expr, $action:expr) => {{
        match $transaction.map(Transaction::state) {
            Some(State::Mongo(session)) => {
                let mut session = session.lock().await;
                $action.session(&mut *session).await.map_err(Error::from)
            }
            _ => $action.await.map_err(Error::from),
        }
    }};
}

impl MongoBackend {
    pub(crate) fn new(database: mongodb::Database) -> Self {
        Self { database }
    }

    /// Connects to the database a connection string names : the connection itself is made on first use.
    pub(crate) async fn connect(connection: &str) -> Result<(Self, String)> {
        let client = mongodb::Client::with_uri_str(connection).await?;
        let database = client.default_database().ok_or_else(|| {
            Error::url("the MongoDB connection string must name a database, like mongodb://host:27017/api_maker")
        })?;
        let name = database.name().to_owned();
        Ok((Self::new(database), name))
    }

    pub(crate) fn database(&self) -> &mongodb::Database {
        &self.database
    }

    fn collection(&self, name: &str) -> mongodb::Collection<Document> {
        self.database.collection::<Document>(name)
    }

    /// Runs a read which gives documents.
    pub(crate) async fn cursor(
        &self,
        operation: Operation,
        transaction: Option<&Transaction>,
    ) -> Result<Cursor<Document>> {
        match operation {
            Operation::Find { collection, spec } => {
                let collection = self.collection(&collection);
                let find = build_find(&collection, spec);
                match transaction.map(Transaction::state) {
                    Some(State::Mongo(session)) => {
                        let mut session = session.lock().await;
                        let mut cursor = find.session(&mut *session).await?;
                        let mut all = Vec::new();
                        while let Some(document) = cursor.next(&mut session).await {
                            all.push(document?);
                        }
                        Ok(Cursor::from_documents(all))
                    }
                    _ => Ok(Cursor::from_driver(find.await?)),
                }
            }
            Operation::Aggregate { collection, pipeline, max_time } => {
                let collection = self.collection(&collection);
                let mut aggregate = collection.aggregate(pipeline);
                if let Some(max_time) = max_time {
                    aggregate = aggregate.max_time(max_time);
                }
                match transaction.map(Transaction::state) {
                    Some(State::Mongo(session)) => {
                        let mut session = session.lock().await;
                        let mut cursor = aggregate.session(&mut *session).await?;
                        let mut all = Vec::new();
                        while let Some(document) = cursor.next(&mut session).await {
                            all.push(document?);
                        }
                        Ok(Cursor::from_documents(all))
                    }
                    _ => Ok(Cursor::from_driver(aggregate.await?)),
                }
            }
            other => match self.execute(other, transaction).await? {
                Reply::Documents(documents) => Ok(Cursor::from_documents(documents)),
                reply => Err(crate::unexpected(&reply)),
            },
        }
    }

    /// Runs an operation.
    #[allow(clippy::too_many_lines)]
    pub(crate) async fn execute(&self, operation: Operation, transaction: Option<&Transaction>) -> Result<Reply> {
        Ok(match operation {
            Operation::Ping => {
                self.database.run_command(doc! { "ping": 1 }).await?;
                Reply::Unit
            }
            Operation::Info => Reply::One(Some(self.info().await?)),
            Operation::ListCollections => {
                let names = in_session!(transaction, self.database.list_collection_names())?;
                Reply::Names(names)
            }
            Operation::CreateCollection { collection } => {
                in_session!(transaction, self.database.create_collection(&collection))?;
                Reply::Unit
            }
            Operation::DropCollection { collection } => {
                in_session!(transaction, self.collection(&collection).drop())?;
                Reply::Unit
            }
            Operation::DropDatabase => {
                self.database.drop().await?;
                Reply::Unit
            }
            Operation::Find { .. } | Operation::Aggregate { .. } => {
                let cursor = Box::pin(self.cursor(operation, transaction)).await?;
                Reply::Documents(cursor.try_collect().await?)
            }
            Operation::Count { collection, filter, skip, limit, max_time } => {
                let collection = self.collection(&collection);
                let mut count = collection.count_documents(filter);
                if let Some(max_time) = max_time {
                    count = count.max_time(max_time);
                }
                if let Some(skip) = skip {
                    count = count.skip(skip);
                }
                if let Some(limit) = limit {
                    count = count.limit(limit);
                }
                Reply::Count(in_session!(transaction, count)?)
            }
            Operation::EstimatedCount { collection } => {
                Reply::Count(self.collection(&collection).estimated_document_count().await?)
            }
            Operation::Distinct { collection, field, filter } => {
                let collection = self.collection(&collection);
                Reply::Values(in_session!(transaction, collection.distinct(field, filter))?)
            }
            Operation::Insert { collection, documents, ordered } => {
                let collection = self.collection(&collection);
                if documents.len() == 1 && ordered {
                    let mut documents = documents;
                    let document = documents.remove(0);
                    let result = in_session!(transaction, collection.insert_one(document))?;
                    Reply::Inserted(vec![result.inserted_id])
                } else {
                    let count = documents.len();
                    let result = in_session!(transaction, collection.insert_many(documents).ordered(ordered))?;
                    let mut ids = vec![Bson::Null; count];
                    for (at, id) in result.inserted_ids {
                        if let Some(slot) = ids.get_mut(at) {
                            *slot = id;
                        }
                    }
                    Reply::Inserted(ids)
                }
            }
            Operation::Update { collection, filter, update, multi, upsert } => {
                let collection = self.collection(&collection);
                let update = driver_update(update);
                let result = if multi {
                    in_session!(transaction, collection.update_many(filter, update).upsert(upsert))?
                } else {
                    in_session!(transaction, collection.update_one(filter, update).upsert(upsert))?
                };
                Reply::Updated {
                    matched: result.matched_count,
                    modified: result.modified_count,
                    upserted: result.upserted_id,
                }
            }
            Operation::Replace { collection, filter, replacement, upsert } => {
                let collection = self.collection(&collection);
                let result = in_session!(transaction, collection.replace_one(filter, replacement).upsert(upsert))?;
                Reply::Updated {
                    matched: result.matched_count,
                    modified: result.modified_count,
                    upserted: result.upserted_id,
                }
            }
            Operation::Delete { collection, filter, multi } => {
                let collection = self.collection(&collection);
                let result = if multi {
                    in_session!(transaction, collection.delete_many(filter))?
                } else {
                    in_session!(transaction, collection.delete_one(filter))?
                };
                Reply::Deleted(result.deleted_count)
            }
            Operation::FindAndModify { collection, filter, modify, sort, projection, upsert, return_new } => {
                let collection = self.collection(&collection);
                let which = if return_new {
                    mongodb::options::ReturnDocument::After
                } else {
                    mongodb::options::ReturnDocument::Before
                };
                let found = match modify {
                    Modify::Update(update) => {
                        let mut action = collection
                            .find_one_and_update(filter, driver_update(update))
                            .upsert(upsert)
                            .return_document(which);
                        if let Some(sort) = sort {
                            action = action.sort(sort);
                        }
                        if let Some(projection) = projection {
                            action = action.projection(projection);
                        }
                        in_session!(transaction, action)?
                    }
                    Modify::Replace(replacement) => {
                        let mut action =
                            collection.find_one_and_replace(filter, replacement).upsert(upsert).return_document(which);
                        if let Some(sort) = sort {
                            action = action.sort(sort);
                        }
                        if let Some(projection) = projection {
                            action = action.projection(projection);
                        }
                        in_session!(transaction, action)?
                    }
                    Modify::Delete => {
                        let mut action = collection.find_one_and_delete(filter);
                        if let Some(sort) = sort {
                            action = action.sort(sort);
                        }
                        if let Some(projection) = projection {
                            action = action.projection(projection);
                        }
                        in_session!(transaction, action)?
                    }
                };
                Reply::One(found)
            }
            Operation::CreateIndexes { collection, indexes } => {
                let mut command = doc! { "createIndexes": collection.as_str() };
                command.insert("indexes", indexes.into_iter().map(Bson::Document).collect::<Vec<_>>());
                self.database.run_command(command).await?;
                Reply::Unit
            }
            Operation::ListIndexes { collection } => {
                match self.database.run_command(doc! { "listIndexes": collection.as_str() }).await {
                    Ok(answer) => {
                        let batch = answer
                            .get_document("cursor")
                            .and_then(|cursor| cursor.get_array("firstBatch"))
                            .map(|batch| batch.iter().filter_map(Bson::as_document).cloned().collect())
                            .unwrap_or_default();
                        Reply::Documents(batch)
                    }
                    Err(error) => return Err(error.into()),
                }
            }
            Operation::DropIndex { collection, name } => {
                let collection = self.collection(&collection);
                match name {
                    Some(name) => in_session!(transaction, collection.drop_index(name))?,
                    None => in_session!(transaction, collection.drop_indexes())?,
                }
                Reply::Unit
            }
        })
    }

    async fn info(&self) -> Result<Document> {
        let stats = self.database.run_command(doc! { "dbStats": 1, "scale": 1 }).await?;
        let mut collections = Vec::new();
        for name in self.database.list_collection_names().await? {
            let count = self.collection(&name).estimated_document_count().await.unwrap_or(0);
            collections.push(Bson::Document(doc! { "name": name, "count": i64::try_from(count).unwrap_or(i64::MAX) }));
        }
        Ok(doc! {
            "kind": "mongodb",
            "database": self.database.name(),
            "dataSize": stats.get("dataSize").cloned().unwrap_or(Bson::Null),
            "storageSize": stats.get("storageSize").cloned().unwrap_or(Bson::Null),
            "indexes": stats.get("indexes").cloned().unwrap_or(Bson::Null),
            "indexSize": stats.get("indexSize").cloned().unwrap_or(Bson::Null),
            "collections": collections,
        })
    }
}

/// A find of the driver on a collection which outlives it.
fn build_find(collection: &mongodb::Collection<Document>, spec: FindSpec) -> mongodb::action::Find<'_, Document> {
    let mut find = collection.find(spec.filter);
    if let Some(sort) = spec.sort {
        find = find.sort(sort);
    }
    if let Some(projection) = spec.projection {
        find = find.projection(projection);
    }
    if let Some(skip) = spec.skip {
        find = find.skip(skip);
    }
    if let Some(limit) = spec.limit {
        find = find.limit(limit);
    }
    if let Some(max_time) = spec.max_time {
        find = find.max_time(max_time);
    }
    find
}

fn driver_update(update: UpdateModifications) -> mongodb::options::UpdateModifications {
    match update {
        UpdateModifications::Document(document) => mongodb::options::UpdateModifications::Document(document),
        UpdateModifications::Pipeline(stages) => mongodb::options::UpdateModifications::Pipeline(stages),
    }
}
