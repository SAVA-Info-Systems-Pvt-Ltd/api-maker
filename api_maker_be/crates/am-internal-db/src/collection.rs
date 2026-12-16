//! A collection and the builders of its operations, named and shaped as the `mongodb` crate's : each builder takes
//! its options by methods (`.sort(…)`, `.upsert(true)`…) and runs when it is awaited.

use std::borrow::Borrow;
use std::future::{Future, IntoFuture};
use std::marker::PhantomData;
use std::pin::Pin;
use std::time::Duration;

use bson::{Bson, Document};

use crate::cursor::Cursor;
use crate::operation::{FindSpec, Modify, Operation, Reply, UpdateModifications};
use crate::options::results::{
    CreateIndexResult, CreateIndexesResult, DeleteResult, InsertManyResult, InsertOneResult, UpdateResult, inserted,
};
use crate::options::{IndexModel, ReturnDocument, UpdateOptions, index_spec};
use crate::{Result, Store, unexpected};

type Boxed<T> = Pin<Box<dyn Future<Output = Result<T>> + Send + 'static>>;

/// A collection of the store.
pub struct Collection<T = Document> {
    store: Store,
    name: String,
    _type: PhantomData<fn() -> T>,
}

impl<T> Clone for Collection<T> {
    fn clone(&self) -> Self {
        Self { store: self.store.clone(), name: self.name.clone(), _type: PhantomData }
    }
}

impl<T> std::fmt::Debug for Collection<T> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Collection").field("store", &self.store).field("name", &self.name).finish()
    }
}

impl<T> Collection<T> {
    pub(crate) fn new(store: Store, name: &str) -> Self {
        Self { store, name: name.to_owned(), _type: PhantomData }
    }

    /// The name of the collection.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// `<database>.<collection>`.
    #[must_use]
    pub fn namespace(&self) -> String {
        format!("{}.{}", self.store.name(), self.name)
    }

    /// The store of the collection.
    #[must_use]
    pub fn store(&self) -> &Store {
        &self.store
    }

    /// The same collection, of another type of document (as the driver's).
    #[must_use]
    pub fn clone_with_type<U>(&self) -> Collection<U> {
        Collection::new(self.store.clone(), &self.name)
    }
}

impl Collection<Document> {
    /// The documents matching a filter.
    pub fn find(&self, filter: Document) -> Find {
        Find { collection: self.clone(), spec: FindSpec { filter, ..FindSpec::default() } }
    }

    /// The first document matching a filter.
    pub fn find_one(&self, filter: Document) -> FindOne {
        FindOne { collection: self.clone(), spec: FindSpec { filter, ..FindSpec::default() } }
    }

    /// Inserts a document (an `_id` is made, first, when it has none).
    pub fn insert_one(&self, document: impl Borrow<Document>) -> InsertOne {
        InsertOne { collection: self.clone(), document: document.borrow().clone() }
    }

    /// Inserts documents : in their order, stopping at the first refused one (`ordered`, by default), or every one
    /// which can be.
    pub fn insert_many(&self, documents: impl IntoIterator<Item = impl Borrow<Document>>) -> InsertMany {
        InsertMany {
            collection: self.clone(),
            documents: documents.into_iter().map(|document| document.borrow().clone()).collect(),
            ordered: true,
        }
    }

    /// Updates the first document matching a filter.
    pub fn update_one(&self, filter: Document, update: impl Into<UpdateModifications>) -> UpdateOne {
        UpdateOne { collection: self.clone(), filter, update: update.into(), upsert: false }
    }

    /// Updates every document matching a filter.
    pub fn update_many(&self, filter: Document, update: impl Into<UpdateModifications>) -> UpdateMany {
        UpdateMany { collection: self.clone(), filter, update: update.into(), upsert: false }
    }

    /// Replaces the first document matching a filter.
    pub fn replace_one(&self, filter: Document, replacement: impl Borrow<Document>) -> ReplaceOne {
        ReplaceOne { collection: self.clone(), filter, replacement: replacement.borrow().clone(), upsert: false }
    }

    /// Deletes the first document matching a filter.
    pub fn delete_one(&self, filter: Document) -> DeleteOne {
        DeleteOne { collection: self.clone(), filter }
    }

    /// Deletes every document matching a filter.
    pub fn delete_many(&self, filter: Document) -> DeleteMany {
        DeleteMany { collection: self.clone(), filter }
    }

    /// How many documents match a filter.
    pub fn count_documents(&self, filter: Document) -> CountDocuments {
        CountDocuments { collection: self.clone(), filter, skip: None, limit: None, max_time: None }
    }

    /// How many documents the collection has.
    pub fn estimated_document_count(&self) -> EstimatedDocumentCount {
        EstimatedDocumentCount { collection: self.clone() }
    }

    /// The distinct values of a field in the documents matching a filter.
    pub fn distinct(&self, field: impl AsRef<str>, filter: Document) -> Distinct {
        Distinct { collection: self.clone(), field: field.as_ref().to_owned(), filter }
    }

    /// Updates the first document matching a filter and gives it, before or after.
    pub fn find_one_and_update(&self, filter: Document, update: impl Into<UpdateModifications>) -> FindOneAndUpdate {
        FindOneAndUpdate { modify: FindAndModify::new(self.clone(), filter, Modify::Update(update.into())) }
    }

    /// Replaces the first document matching a filter and gives it, before or after.
    pub fn find_one_and_replace(&self, filter: Document, replacement: impl Borrow<Document>) -> FindOneAndReplace {
        FindOneAndReplace {
            modify: FindAndModify::new(self.clone(), filter, Modify::Replace(replacement.borrow().clone())),
        }
    }

    /// Deletes the first document matching a filter and gives it.
    pub fn find_one_and_delete(&self, filter: Document) -> FindOneAndDelete {
        FindOneAndDelete { modify: FindAndModify::new(self.clone(), filter, Modify::Delete) }
    }

    /// Runs a pipeline of aggregation.
    pub fn aggregate(&self, pipeline: impl IntoIterator<Item = Document>) -> Aggregate {
        Aggregate { collection: self.clone(), pipeline: pipeline.into_iter().collect(), max_time: None }
    }

    /// Makes an index.
    pub fn create_index(&self, index: IndexModel) -> CreateIndex {
        CreateIndex { collection: self.clone(), index }
    }

    /// Makes indexes.
    pub fn create_indexes(&self, indexes: impl IntoIterator<Item = IndexModel>) -> CreateIndexes {
        CreateIndexes { collection: self.clone(), indexes: indexes.into_iter().collect() }
    }

    /// The specifications of the indexes, as `listIndexes` gives them.
    pub fn list_indexes(&self) -> ListIndexes {
        ListIndexes { collection: self.clone() }
    }

    /// The names of the indexes.
    pub fn list_index_names(&self) -> ListIndexNames {
        ListIndexNames { collection: self.clone() }
    }

    /// Drops an index by its name.
    pub fn drop_index(&self, name: impl AsRef<str>) -> DropIndex {
        DropIndex { collection: self.clone(), name: name.as_ref().to_owned() }
    }

    /// Drops every index but the one of `_id`.
    pub fn drop_indexes(&self) -> DropIndexes {
        DropIndexes { collection: self.clone() }
    }

    /// Drops the collection, its documents and its indexes. A collection which is not there is no error.
    pub fn drop(&self) -> DropCollection {
        DropCollection { collection: self.clone() }
    }
}

/// Implements `IntoFuture` for a builder : `run` makes the future of its operation.
macro_rules! awaitable {
    ($builder:ty, $output:ty) => {
        impl IntoFuture for $builder {
            type Output = Result<$output>;
            type IntoFuture = Boxed<$output>;

            fn into_future(self) -> Self::IntoFuture {
                Box::pin(self.run())
            }
        }
    };
}

/// The builder of `find`.
#[must_use]
pub struct Find {
    collection: Collection,
    spec: FindSpec,
}

impl Find {
    /// The order of the documents.
    pub fn sort(mut self, sort: Document) -> Self {
        self.spec.sort = Some(sort);
        self
    }

    /// The fields given back.
    pub fn projection(mut self, projection: Document) -> Self {
        self.spec.projection = Some(projection);
        self
    }

    /// How many documents at most.
    pub fn limit(mut self, limit: i64) -> Self {
        self.spec.limit = Some(limit);
        self
    }

    /// How many documents are skipped first.
    pub fn skip(mut self, skip: u64) -> Self {
        self.spec.skip = Some(skip);
        self
    }

    /// The deadline of the read : past it, the read fails (MongoDB's code 50).
    pub fn max_time(mut self, max_time: Duration) -> Self {
        self.spec.max_time = Some(max_time);
        self
    }

    /// Accepted as the driver accepts it ; every store sorts in memory or on disk as it needs.
    pub fn allow_disk_use(self, _allow: bool) -> Self {
        self
    }

    /// Accepted as the driver accepts it : how many documents come in one batch.
    pub fn batch_size(self, _size: u32) -> Self {
        self
    }

    async fn run(self) -> Result<Cursor<Document>> {
        let store = self.collection.store.clone();
        store.cursor(Operation::Find { collection: self.collection.name, spec: self.spec }).await
    }
}

awaitable!(Find, Cursor<Document>);

/// The builder of `find_one`.
#[must_use]
pub struct FindOne {
    collection: Collection,
    spec: FindSpec,
}

impl FindOne {
    /// Which document comes first.
    pub fn sort(mut self, sort: Document) -> Self {
        self.spec.sort = Some(sort);
        self
    }

    /// The fields given back.
    pub fn projection(mut self, projection: Document) -> Self {
        self.spec.projection = Some(projection);
        self
    }

    /// How many documents are skipped first.
    pub fn skip(mut self, skip: u64) -> Self {
        self.spec.skip = Some(skip);
        self
    }

    /// The deadline of the read.
    pub fn max_time(mut self, max_time: Duration) -> Self {
        self.spec.max_time = Some(max_time);
        self
    }

    async fn run(mut self) -> Result<Option<Document>> {
        use futures_util::TryStreamExt as _;
        self.spec.limit = Some(-1);
        let store = self.collection.store.clone();
        let mut cursor = store.cursor(Operation::Find { collection: self.collection.name, spec: self.spec }).await?;
        cursor.try_next().await
    }
}

awaitable!(FindOne, Option<Document>);

/// The builder of `insert_one`.
#[must_use]
pub struct InsertOne {
    collection: Collection,
    document: Document,
}

impl InsertOne {
    async fn run(self) -> Result<InsertOneResult> {
        let operation =
            Operation::Insert { collection: self.collection.name, documents: vec![self.document], ordered: true };
        match self.collection.store.execute(operation).await {
            Ok(Reply::Inserted(mut ids)) if ids.len() == 1 => Ok(InsertOneResult { inserted_id: ids.remove(0) }),
            Ok(other) => Err(unexpected(&other)),
            Err(error) => Err(single_insert_error(error)),
        }
    }
}

/// The error of `insert_one` : the error of its document, not of a list of documents.
fn single_insert_error(error: crate::Error) -> crate::Error {
    match error.kind() {
        crate::ErrorKind::InsertMany { errors, .. } if errors.len() == 1 => {
            let (_, code, message) = &errors[0];
            crate::Error::write(*code, message.clone())
        }
        _ => error,
    }
}

awaitable!(InsertOne, InsertOneResult);

/// The builder of `insert_many`.
#[must_use]
pub struct InsertMany {
    collection: Collection,
    documents: Vec<Document>,
    ordered: bool,
}

impl InsertMany {
    /// Whether the first refused document stops the others (true by default).
    pub fn ordered(mut self, ordered: bool) -> Self {
        self.ordered = ordered;
        self
    }

    async fn run(self) -> Result<InsertManyResult> {
        let operation =
            Operation::Insert { collection: self.collection.name, documents: self.documents, ordered: self.ordered };
        match self.collection.store.execute(operation).await? {
            Reply::Inserted(ids) => Ok(inserted(ids)),
            other => Err(unexpected(&other)),
        }
    }
}

awaitable!(InsertMany, InsertManyResult);

fn update_result(reply: Reply) -> Result<UpdateResult> {
    match reply {
        Reply::Updated { matched, modified, upserted } => {
            Ok(UpdateResult { matched_count: matched, modified_count: modified, upserted_id: upserted })
        }
        other => Err(unexpected(&other)),
    }
}

/// The builder of `update_one`.
#[must_use]
pub struct UpdateOne {
    collection: Collection,
    filter: Document,
    update: UpdateModifications,
    upsert: bool,
}

impl UpdateOne {
    /// Inserts a document when none matches.
    pub fn upsert(mut self, upsert: bool) -> Self {
        self.upsert = upsert;
        self
    }

    /// The options of the driver : `upsert` is taken.
    pub fn with_options(mut self, options: impl Into<Option<UpdateOptions>>) -> Self {
        if let Some(options) = options.into() {
            self.upsert = options.upsert.unwrap_or(self.upsert);
        }
        self
    }

    async fn run(self) -> Result<UpdateResult> {
        let operation = Operation::Update {
            collection: self.collection.name,
            filter: self.filter,
            update: self.update,
            multi: false,
            upsert: self.upsert,
        };
        update_result(self.collection.store.execute(operation).await?)
    }
}

awaitable!(UpdateOne, UpdateResult);

/// The builder of `update_many`.
#[must_use]
pub struct UpdateMany {
    collection: Collection,
    filter: Document,
    update: UpdateModifications,
    upsert: bool,
}

impl UpdateMany {
    /// Inserts a document when none matches.
    pub fn upsert(mut self, upsert: bool) -> Self {
        self.upsert = upsert;
        self
    }

    /// The options of the driver : `upsert` is taken.
    pub fn with_options(mut self, options: impl Into<Option<UpdateOptions>>) -> Self {
        if let Some(options) = options.into() {
            self.upsert = options.upsert.unwrap_or(self.upsert);
        }
        self
    }

    async fn run(self) -> Result<UpdateResult> {
        let operation = Operation::Update {
            collection: self.collection.name,
            filter: self.filter,
            update: self.update,
            multi: true,
            upsert: self.upsert,
        };
        update_result(self.collection.store.execute(operation).await?)
    }
}

awaitable!(UpdateMany, UpdateResult);

/// The builder of `replace_one`.
#[must_use]
pub struct ReplaceOne {
    collection: Collection,
    filter: Document,
    replacement: Document,
    upsert: bool,
}

impl ReplaceOne {
    /// Inserts the document when none matches.
    pub fn upsert(mut self, upsert: bool) -> Self {
        self.upsert = upsert;
        self
    }

    async fn run(self) -> Result<UpdateResult> {
        let operation = Operation::Replace {
            collection: self.collection.name,
            filter: self.filter,
            replacement: self.replacement,
            upsert: self.upsert,
        };
        update_result(self.collection.store.execute(operation).await?)
    }
}

awaitable!(ReplaceOne, UpdateResult);

fn delete_result(reply: Reply) -> Result<DeleteResult> {
    match reply {
        Reply::Deleted(count) => Ok(DeleteResult { deleted_count: count }),
        other => Err(unexpected(&other)),
    }
}

/// The builder of `delete_one`.
#[must_use]
pub struct DeleteOne {
    collection: Collection,
    filter: Document,
}

impl DeleteOne {
    async fn run(self) -> Result<DeleteResult> {
        let operation = Operation::Delete { collection: self.collection.name, filter: self.filter, multi: false };
        delete_result(self.collection.store.execute(operation).await?)
    }
}

awaitable!(DeleteOne, DeleteResult);

/// The builder of `delete_many`.
#[must_use]
pub struct DeleteMany {
    collection: Collection,
    filter: Document,
}

impl DeleteMany {
    async fn run(self) -> Result<DeleteResult> {
        let operation = Operation::Delete { collection: self.collection.name, filter: self.filter, multi: true };
        delete_result(self.collection.store.execute(operation).await?)
    }
}

awaitable!(DeleteMany, DeleteResult);

/// The builder of `count_documents`.
#[must_use]
pub struct CountDocuments {
    collection: Collection,
    filter: Document,
    skip: Option<u64>,
    limit: Option<u64>,
    max_time: Option<Duration>,
}

impl CountDocuments {
    /// How many documents are skipped first.
    pub fn skip(mut self, skip: u64) -> Self {
        self.skip = Some(skip);
        self
    }

    /// How many documents are counted at most.
    pub fn limit(mut self, limit: u64) -> Self {
        self.limit = Some(limit);
        self
    }

    /// The deadline of the count : past it, the count fails with MongoDB's code 50.
    pub fn max_time(mut self, max_time: Duration) -> Self {
        self.max_time = Some(max_time);
        self
    }

    async fn run(self) -> Result<u64> {
        let operation = Operation::Count {
            collection: self.collection.name,
            filter: self.filter,
            skip: self.skip,
            limit: self.limit,
            max_time: self.max_time,
        };
        match self.collection.store.execute(operation).await? {
            Reply::Count(count) => Ok(count),
            other => Err(unexpected(&other)),
        }
    }
}

awaitable!(CountDocuments, u64);

/// The builder of `estimated_document_count`.
#[must_use]
pub struct EstimatedDocumentCount {
    collection: Collection,
}

impl EstimatedDocumentCount {
    async fn run(self) -> Result<u64> {
        match self.collection.store.execute(Operation::EstimatedCount { collection: self.collection.name }).await? {
            Reply::Count(count) => Ok(count),
            other => Err(unexpected(&other)),
        }
    }
}

awaitable!(EstimatedDocumentCount, u64);

/// The builder of `distinct`.
#[must_use]
pub struct Distinct {
    collection: Collection,
    field: String,
    filter: Document,
}

impl Distinct {
    async fn run(self) -> Result<Vec<Bson>> {
        let operation =
            Operation::Distinct { collection: self.collection.name, field: self.field, filter: self.filter };
        match self.collection.store.execute(operation).await? {
            Reply::Values(values) => Ok(values),
            other => Err(unexpected(&other)),
        }
    }
}

awaitable!(Distinct, Vec<Bson>);

/// What the `find_one_and_…` builders share.
struct FindAndModify {
    collection: Collection,
    filter: Document,
    modify: Modify,
    sort: Option<Document>,
    projection: Option<Document>,
    upsert: bool,
    return_new: bool,
}

impl FindAndModify {
    fn new(collection: Collection, filter: Document, modify: Modify) -> Self {
        Self { collection, filter, modify, sort: None, projection: None, upsert: false, return_new: false }
    }

    async fn run(self) -> Result<Option<Document>> {
        let operation = Operation::FindAndModify {
            collection: self.collection.name,
            filter: self.filter,
            modify: self.modify,
            sort: self.sort,
            projection: self.projection,
            upsert: self.upsert,
            return_new: self.return_new,
        };
        match self.collection.store.execute(operation).await? {
            Reply::One(found) => Ok(found),
            other => Err(unexpected(&other)),
        }
    }
}

/// The builder of `find_one_and_update`.
#[must_use]
pub struct FindOneAndUpdate {
    modify: FindAndModify,
}

impl FindOneAndUpdate {
    /// The document given back : before the update (by default) or after.
    #[allow(clippy::needless_pass_by_value)] // The driver's signature.
    pub fn return_document(mut self, which: ReturnDocument) -> Self {
        self.modify.return_new = matches!(which, ReturnDocument::After);
        self
    }

    /// Inserts a document when none matches.
    pub fn upsert(mut self, upsert: bool) -> Self {
        self.modify.upsert = upsert;
        self
    }

    /// Which document is updated when several match.
    pub fn sort(mut self, sort: Document) -> Self {
        self.modify.sort = Some(sort);
        self
    }

    /// The fields given back.
    pub fn projection(mut self, projection: Document) -> Self {
        self.modify.projection = Some(projection);
        self
    }

    async fn run(self) -> Result<Option<Document>> {
        self.modify.run().await
    }
}

awaitable!(FindOneAndUpdate, Option<Document>);

/// The builder of `find_one_and_replace`.
#[must_use]
pub struct FindOneAndReplace {
    modify: FindAndModify,
}

impl FindOneAndReplace {
    /// The document given back : before the replacement (by default) or after.
    #[allow(clippy::needless_pass_by_value)] // The driver's signature.
    pub fn return_document(mut self, which: ReturnDocument) -> Self {
        self.modify.return_new = matches!(which, ReturnDocument::After);
        self
    }

    /// Inserts the document when none matches.
    pub fn upsert(mut self, upsert: bool) -> Self {
        self.modify.upsert = upsert;
        self
    }

    /// Which document is replaced when several match.
    pub fn sort(mut self, sort: Document) -> Self {
        self.modify.sort = Some(sort);
        self
    }

    /// The fields given back.
    pub fn projection(mut self, projection: Document) -> Self {
        self.modify.projection = Some(projection);
        self
    }

    async fn run(self) -> Result<Option<Document>> {
        self.modify.run().await
    }
}

awaitable!(FindOneAndReplace, Option<Document>);

/// The builder of `find_one_and_delete`.
#[must_use]
pub struct FindOneAndDelete {
    modify: FindAndModify,
}

impl FindOneAndDelete {
    /// Which document is deleted when several match.
    pub fn sort(mut self, sort: Document) -> Self {
        self.modify.sort = Some(sort);
        self
    }

    /// The fields given back.
    pub fn projection(mut self, projection: Document) -> Self {
        self.modify.projection = Some(projection);
        self
    }

    async fn run(self) -> Result<Option<Document>> {
        self.modify.run().await
    }
}

awaitable!(FindOneAndDelete, Option<Document>);

/// The builder of `aggregate`.
#[must_use]
pub struct Aggregate {
    collection: Collection,
    pipeline: Vec<Document>,
    max_time: Option<Duration>,
}

impl Aggregate {
    /// The deadline of the pipeline.
    pub fn max_time(mut self, max_time: Duration) -> Self {
        self.max_time = Some(max_time);
        self
    }

    /// Accepted as the driver accepts it.
    pub fn allow_disk_use(self, _allow: bool) -> Self {
        self
    }

    /// Accepted as the driver accepts it.
    pub fn batch_size(self, _size: u32) -> Self {
        self
    }

    async fn run(self) -> Result<Cursor<Document>> {
        let store = self.collection.store.clone();
        store
            .cursor(Operation::Aggregate {
                collection: self.collection.name,
                pipeline: self.pipeline,
                max_time: self.max_time,
            })
            .await
    }
}

awaitable!(Aggregate, Cursor<Document>);

/// The builder of `create_index`.
#[must_use]
pub struct CreateIndex {
    collection: Collection,
    index: IndexModel,
}

impl CreateIndex {
    async fn run(self) -> Result<CreateIndexResult> {
        let spec = index_spec(&self.index)?;
        let name = spec.get_str("name").unwrap_or_default().to_owned();
        self.collection
            .store
            .execute(Operation::CreateIndexes { collection: self.collection.name, indexes: vec![spec] })
            .await?;
        Ok(CreateIndexResult { index_name: name })
    }
}

awaitable!(CreateIndex, CreateIndexResult);

/// The builder of `create_indexes`.
#[must_use]
pub struct CreateIndexes {
    collection: Collection,
    indexes: Vec<IndexModel>,
}

impl CreateIndexes {
    async fn run(self) -> Result<CreateIndexesResult> {
        let specs = self.indexes.iter().map(index_spec).collect::<Result<Vec<_>>>()?;
        let names = specs.iter().map(|spec| spec.get_str("name").unwrap_or_default().to_owned()).collect();
        self.collection
            .store
            .execute(Operation::CreateIndexes { collection: self.collection.name, indexes: specs })
            .await?;
        Ok(CreateIndexesResult { index_names: names })
    }
}

awaitable!(CreateIndexes, CreateIndexesResult);

/// The builder of `list_indexes`.
#[must_use]
pub struct ListIndexes {
    collection: Collection,
}

impl ListIndexes {
    async fn run(self) -> Result<Vec<Document>> {
        match self.collection.store.execute(Operation::ListIndexes { collection: self.collection.name }).await? {
            Reply::Documents(specs) => Ok(specs),
            other => Err(unexpected(&other)),
        }
    }
}

awaitable!(ListIndexes, Vec<Document>);

/// The builder of `list_index_names`.
#[must_use]
pub struct ListIndexNames {
    collection: Collection,
}

impl ListIndexNames {
    async fn run(self) -> Result<Vec<String>> {
        match self.collection.store.execute(Operation::ListIndexes { collection: self.collection.name }).await? {
            Reply::Documents(specs) => {
                Ok(specs.iter().filter_map(|spec| spec.get_str("name").ok().map(str::to_owned)).collect())
            }
            other => Err(unexpected(&other)),
        }
    }
}

awaitable!(ListIndexNames, Vec<String>);

/// The builder of `drop_index`.
#[must_use]
pub struct DropIndex {
    collection: Collection,
    name: String,
}

impl DropIndex {
    async fn run(self) -> Result<()> {
        let operation = Operation::DropIndex { collection: self.collection.name, name: Some(self.name) };
        self.collection.store.execute(operation).await.map(|_| ())
    }
}

awaitable!(DropIndex, ());

/// The builder of `drop_indexes`.
#[must_use]
pub struct DropIndexes {
    collection: Collection,
}

impl DropIndexes {
    async fn run(self) -> Result<()> {
        let operation = Operation::DropIndex { collection: self.collection.name, name: None };
        self.collection.store.execute(operation).await.map(|_| ())
    }
}

awaitable!(DropIndexes, ());

/// The builder of `drop`.
#[must_use]
pub struct DropCollection {
    collection: Collection,
}

impl DropCollection {
    async fn run(self) -> Result<()> {
        self.collection.store.execute(Operation::DropCollection { collection: self.collection.name }).await.map(|_| ())
    }
}

awaitable!(DropCollection, ());
