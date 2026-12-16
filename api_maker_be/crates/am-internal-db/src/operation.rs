//! The operations of the store as data : what the builders of a [`crate::Collection`] make, what each backend runs,
//! and what an agent sends to its server (as a BSON document, [`Operation::to_document`]).

use std::time::Duration;

use bson::{Bson, Document, doc};

use crate::{Error, Result};

/// An update : operators (or a whole new document for a replacement), or the stages of a pipeline.
#[derive(Debug, Clone, PartialEq)]
pub enum UpdateModifications {
    /// A document of operators.
    Document(Document),
    /// The stages of a pipeline.
    Pipeline(Vec<Document>),
}

impl From<Document> for UpdateModifications {
    fn from(document: Document) -> Self {
        Self::Document(document)
    }
}

impl From<Vec<Document>> for UpdateModifications {
    fn from(stages: Vec<Document>) -> Self {
        Self::Pipeline(stages)
    }
}

impl UpdateModifications {
    fn to_bson(&self) -> Bson {
        match self {
            Self::Document(document) => Bson::Document(document.clone()),
            Self::Pipeline(stages) => Bson::Array(stages.iter().cloned().map(Bson::Document).collect()),
        }
    }

    fn from_bson(value: &Bson) -> Result<Self> {
        match value {
            Bson::Document(document) => Ok(Self::Document(document.clone())),
            Bson::Array(stages) => Ok(Self::Pipeline(
                stages
                    .iter()
                    .map(|stage| {
                        stage.as_document().cloned().ok_or_else(|| Error::store("a stage of an update is no document"))
                    })
                    .collect::<Result<_>>()?,
            )),
            _ => Err(Error::store("an update is a document or a list of stages")),
        }
    }
}

/// What a find reads.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FindSpec {
    /// The filter.
    pub filter: Document,
    /// The sort.
    pub sort: Option<Document>,
    /// The projection.
    pub projection: Option<Document>,
    /// How many documents are skipped.
    pub skip: Option<u64>,
    /// How many documents at most (a negative limit is its absolute value, as in MongoDB).
    pub limit: Option<i64>,
    /// The deadline of the read.
    pub max_time: Option<Duration>,
}

/// The largest document MongoDB keeps : 16 MB.
pub const MAX_DOCUMENT_SIZE: usize = 16 * 1024 * 1024;

/// What `find_one_and_…` does to the document it finds.
#[derive(Debug, Clone, PartialEq)]
pub enum Modify {
    /// Updates it.
    Update(UpdateModifications),
    /// Replaces it.
    Replace(Document),
    /// Deletes it.
    Delete,
}

/// An operation of the store.
#[derive(Debug, Clone, PartialEq)]
#[allow(missing_docs)]
pub enum Operation {
    Ping,
    Info,
    ListCollections,
    CreateCollection {
        collection: String,
    },
    DropCollection {
        collection: String,
    },
    DropDatabase,
    Find {
        collection: String,
        spec: FindSpec,
    },
    Count {
        collection: String,
        filter: Document,
        skip: Option<u64>,
        limit: Option<u64>,
        max_time: Option<Duration>,
    },
    EstimatedCount {
        collection: String,
    },
    Distinct {
        collection: String,
        field: String,
        filter: Document,
    },
    Aggregate {
        collection: String,
        pipeline: Vec<Document>,
        max_time: Option<Duration>,
    },
    Insert {
        collection: String,
        documents: Vec<Document>,
        ordered: bool,
    },
    Update {
        collection: String,
        filter: Document,
        update: UpdateModifications,
        multi: bool,
        upsert: bool,
    },
    Replace {
        collection: String,
        filter: Document,
        replacement: Document,
        upsert: bool,
    },
    Delete {
        collection: String,
        filter: Document,
        multi: bool,
    },
    FindAndModify {
        collection: String,
        filter: Document,
        modify: Modify,
        sort: Option<Document>,
        projection: Option<Document>,
        upsert: bool,
        return_new: bool,
    },
    CreateIndexes {
        collection: String,
        indexes: Vec<Document>,
    },
    ListIndexes {
        collection: String,
    },
    DropIndex {
        collection: String,
        name: Option<String>,
    },
}

/// What an operation gives.
#[derive(Debug, Clone, PartialEq)]
#[allow(missing_docs)]
pub enum Reply {
    Unit,
    Documents(Vec<Document>),
    One(Option<Document>),
    Inserted(Vec<Bson>),
    Updated { matched: u64, modified: u64, upserted: Option<Bson> },
    Deleted(u64),
    Count(u64),
    Values(Vec<Bson>),
    Names(Vec<String>),
}

fn duration_millis(duration: Option<Duration>) -> Bson {
    duration.map_or(Bson::Null, |duration| Bson::Int64(i64::try_from(duration.as_millis()).unwrap_or(i64::MAX)))
}

fn millis_duration(value: Option<&Bson>) -> Option<Duration> {
    match value {
        Some(Bson::Int64(millis)) => u64::try_from(*millis).ok().map(Duration::from_millis),
        Some(Bson::Int32(millis)) => u64::try_from(*millis).ok().map(Duration::from_millis),
        _ => None,
    }
}

fn optional_document(value: Option<&Document>) -> Bson {
    value.map_or(Bson::Null, |document| Bson::Document(document.clone()))
}

fn documents(value: &[Document]) -> Bson {
    Bson::Array(value.iter().cloned().map(Bson::Document).collect())
}

/// Reads the fields of a request : the error of a field which is not as it should be.
struct Fields<'a>(&'a Document);

impl Fields<'_> {
    fn text(&self, name: &str) -> Result<String> {
        self.0.get_str(name).map(str::to_owned).map_err(|_| Error::store(format!("the request has no text '{name}'")))
    }

    fn document(&self, name: &str) -> Result<Document> {
        self.0.get_document(name).cloned().map_err(|_| Error::store(format!("the request has no document '{name}'")))
    }

    fn optional_document(&self, name: &str) -> Option<Document> {
        self.0.get_document(name).ok().cloned()
    }

    fn flag(&self, name: &str) -> bool {
        self.0.get_bool(name).unwrap_or(false)
    }

    fn number(&self, name: &str) -> Option<i64> {
        match self.0.get(name) {
            Some(Bson::Int32(value)) => Some(i64::from(*value)),
            Some(Bson::Int64(value)) => Some(*value),
            _ => None,
        }
    }

    fn documents(&self, name: &str) -> Result<Vec<Document>> {
        let items = self.0.get_array(name).map_err(|_| Error::store(format!("the request has no list '{name}'")))?;
        items
            .iter()
            .map(|item| {
                item.as_document()
                    .cloned()
                    .ok_or_else(|| Error::store(format!("'{name}' holds a value which is no document")))
            })
            .collect()
    }
}

impl Operation {
    /// The collection the operation is about, when it is about one.
    #[must_use]
    pub fn collection(&self) -> Option<&str> {
        match self {
            Self::Ping | Self::Info | Self::ListCollections | Self::DropDatabase => None,
            Self::CreateCollection { collection }
            | Self::DropCollection { collection }
            | Self::Find { collection, .. }
            | Self::Count { collection, .. }
            | Self::EstimatedCount { collection }
            | Self::Distinct { collection, .. }
            | Self::Aggregate { collection, .. }
            | Self::Insert { collection, .. }
            | Self::Update { collection, .. }
            | Self::Replace { collection, .. }
            | Self::Delete { collection, .. }
            | Self::FindAndModify { collection, .. }
            | Self::CreateIndexes { collection, .. }
            | Self::ListIndexes { collection }
            | Self::DropIndex { collection, .. } => Some(collection),
        }
    }

    /// Whether the operation writes (documents or the catalog).
    #[must_use]
    pub fn writes(&self) -> bool {
        matches!(
            self,
            Self::CreateCollection { .. }
                | Self::DropCollection { .. }
                | Self::DropDatabase
                | Self::Insert { .. }
                | Self::Update { .. }
                | Self::Replace { .. }
                | Self::Delete { .. }
                | Self::FindAndModify { .. }
                | Self::CreateIndexes { .. }
                | Self::DropIndex { .. }
        )
    }

    /// The checks the MongoDB driver makes before it sends an operation, with its texts : the same refusals on every
    /// store.
    ///
    /// # Errors
    ///
    /// An empty update, an update without operators, a replacement with operators, an `insert_many` of nothing, a
    /// document larger than 16 MB, the index name `*`.
    pub fn check(&self) -> Result<()> {
        match self {
            Self::Update { update: UpdateModifications::Document(update), .. }
            | Self::FindAndModify { modify: Modify::Update(UpdateModifications::Document(update)), .. } => {
                match update.keys().next() {
                    None => Err(Error::invalid_argument("update document must not be empty")),
                    Some(first) if !first.starts_with('$') => {
                        Err(Error::invalid_argument("update document must only contain update modifiers"))
                    }
                    Some(_) => Ok(()),
                }
            }
            Self::Replace { replacement, .. }
                if replacement.keys().next().is_some_and(|first| first.starts_with('$')) =>
            {
                Err(Error::invalid_argument("replacement document must not contain update modifiers"))
            }
            Self::Insert { documents, .. } => {
                if documents.is_empty() {
                    return Err(Error::invalid_argument("No documents provided to insert_many"));
                }
                for document in documents {
                    // The size the driver sends : with the `_id` it adds (an ObjectId : 17 bytes).
                    let size = document.to_vec().map(|bytes| bytes.len()).unwrap_or(0)
                        + if document.contains_key("_id") { 0 } else { 17 };
                    if size > MAX_DOCUMENT_SIZE {
                        return Err(Error::invalid_argument(format!(
                            "insert document must be within {MAX_DOCUMENT_SIZE} bytes, but document provided is {size} bytes"
                        )));
                    }
                }
                Ok(())
            }
            Self::DropIndex { name: Some(name), .. } if name == "*" => Err(Error::invalid_argument(
                "Cannot pass name \"*\" to drop_index since more than one index would be dropped.",
            )),
            _ => Ok(()),
        }
    }

    /// The operation as a document, as an agent sends it.
    #[must_use]
    pub fn to_document(&self) -> Document {
        match self {
            Self::Ping => doc! { "op": "ping" },
            Self::Info => doc! { "op": "info" },
            Self::ListCollections => doc! { "op": "listCollections" },
            Self::CreateCollection { collection } => doc! { "op": "createCollection", "collection": collection },
            Self::DropCollection { collection } => doc! { "op": "dropCollection", "collection": collection },
            Self::DropDatabase => doc! { "op": "dropDatabase" },
            Self::Find { collection, spec } => doc! {
                "op": "find", "collection": collection, "filter": spec.filter.clone(),
                "sort": optional_document(spec.sort.as_ref()), "projection": optional_document(spec.projection.as_ref()),
                "skip": spec.skip.map_or(Bson::Null, |skip| Bson::Int64(i64::try_from(skip).unwrap_or(i64::MAX))),
                "limit": spec.limit.map_or(Bson::Null, Bson::Int64), "maxTimeMS": duration_millis(spec.max_time),
            },
            Self::Count { collection, filter, skip, limit, max_time } => doc! {
                "op": "count", "collection": collection, "filter": filter.clone(),
                "skip": skip.map_or(Bson::Null, |skip| Bson::Int64(i64::try_from(skip).unwrap_or(i64::MAX))),
                "limit": limit.map_or(Bson::Null, |limit| Bson::Int64(i64::try_from(limit).unwrap_or(i64::MAX))),
                "maxTimeMS": duration_millis(*max_time),
            },
            Self::EstimatedCount { collection } => doc! { "op": "estimatedCount", "collection": collection },
            Self::Distinct { collection, field, filter } => {
                doc! { "op": "distinct", "collection": collection, "field": field, "filter": filter.clone() }
            }
            Self::Aggregate { collection, pipeline, max_time } => doc! {
                "op": "aggregate", "collection": collection, "pipeline": documents(pipeline), "maxTimeMS": duration_millis(*max_time),
            },
            Self::Insert { collection, documents: inserted, ordered } => {
                doc! { "op": "insert", "collection": collection, "documents": documents(inserted), "ordered": ordered }
            }
            Self::Update { collection, filter, update, multi, upsert } => doc! {
                "op": "update", "collection": collection, "filter": filter.clone(), "update": update.to_bson(),
                "multi": multi, "upsert": upsert,
            },
            Self::Replace { collection, filter, replacement, upsert } => doc! {
                "op": "replace", "collection": collection, "filter": filter.clone(), "replacement": replacement.clone(), "upsert": upsert,
            },
            Self::Delete { collection, filter, multi } => {
                doc! { "op": "delete", "collection": collection, "filter": filter.clone(), "multi": multi }
            }
            Self::FindAndModify { collection, filter, modify, sort, projection, upsert, return_new } => {
                let (kind, with) = match modify {
                    Modify::Update(update) => ("update", update.to_bson()),
                    Modify::Replace(replacement) => ("replace", Bson::Document(replacement.clone())),
                    Modify::Delete => ("delete", Bson::Null),
                };
                doc! {
                    "op": "findAndModify", "collection": collection, "filter": filter.clone(), "kind": kind, "with": with,
                    "sort": optional_document(sort.as_ref()), "projection": optional_document(projection.as_ref()),
                    "upsert": upsert, "new": return_new,
                }
            }
            Self::CreateIndexes { collection, indexes } => {
                doc! { "op": "createIndexes", "collection": collection, "indexes": documents(indexes) }
            }
            Self::ListIndexes { collection } => doc! { "op": "listIndexes", "collection": collection },
            Self::DropIndex { collection, name } => doc! {
                "op": "dropIndex", "collection": collection, "name": name.clone().map_or(Bson::Null, Bson::String),
            },
        }
    }

    /// The operation an agent sent.
    ///
    /// # Errors
    ///
    /// A request which is no operation.
    pub fn from_document(request: &Document) -> Result<Self> {
        let fields = Fields(request);
        let op = fields.text("op")?;
        let collection = || fields.text("collection");
        Ok(match op.as_str() {
            "ping" => Self::Ping,
            "info" => Self::Info,
            "listCollections" => Self::ListCollections,
            "createCollection" => Self::CreateCollection { collection: collection()? },
            "dropCollection" => Self::DropCollection { collection: collection()? },
            "dropDatabase" => Self::DropDatabase,
            "find" => Self::Find {
                collection: collection()?,
                spec: FindSpec {
                    filter: fields.document("filter")?,
                    sort: fields.optional_document("sort"),
                    projection: fields.optional_document("projection"),
                    skip: fields.number("skip").and_then(|skip| u64::try_from(skip).ok()),
                    limit: fields.number("limit"),
                    max_time: millis_duration(request.get("maxTimeMS")),
                },
            },
            "count" => Self::Count {
                collection: collection()?,
                filter: fields.document("filter")?,
                skip: fields.number("skip").and_then(|skip| u64::try_from(skip).ok()),
                limit: fields.number("limit").and_then(|limit| u64::try_from(limit).ok()),
                max_time: millis_duration(request.get("maxTimeMS")),
            },
            "estimatedCount" => Self::EstimatedCount { collection: collection()? },
            "distinct" => Self::Distinct {
                collection: collection()?,
                field: fields.text("field")?,
                filter: fields.document("filter")?,
            },
            "aggregate" => Self::Aggregate {
                collection: collection()?,
                pipeline: fields.documents("pipeline")?,
                max_time: millis_duration(request.get("maxTimeMS")),
            },
            "insert" => Self::Insert {
                collection: collection()?,
                documents: fields.documents("documents")?,
                ordered: fields.flag("ordered"),
            },
            "update" => Self::Update {
                collection: collection()?,
                filter: fields.document("filter")?,
                update: UpdateModifications::from_bson(request.get("update").unwrap_or(&Bson::Null))?,
                multi: fields.flag("multi"),
                upsert: fields.flag("upsert"),
            },
            "replace" => Self::Replace {
                collection: collection()?,
                filter: fields.document("filter")?,
                replacement: fields.document("replacement")?,
                upsert: fields.flag("upsert"),
            },
            "delete" => Self::Delete {
                collection: collection()?,
                filter: fields.document("filter")?,
                multi: fields.flag("multi"),
            },
            "findAndModify" => Self::FindAndModify {
                collection: collection()?,
                filter: fields.document("filter")?,
                modify: match fields.text("kind")?.as_str() {
                    "update" => {
                        Modify::Update(UpdateModifications::from_bson(request.get("with").unwrap_or(&Bson::Null))?)
                    }
                    "replace" => Modify::Replace(fields.document("with")?),
                    "delete" => Modify::Delete,
                    other => return Err(Error::store(format!("an unknown kind of findAndModify : {other}"))),
                },
                sort: fields.optional_document("sort"),
                projection: fields.optional_document("projection"),
                upsert: fields.flag("upsert"),
                return_new: fields.flag("new"),
            },
            "createIndexes" => Self::CreateIndexes { collection: collection()?, indexes: fields.documents("indexes")? },
            "listIndexes" => Self::ListIndexes { collection: collection()? },
            "dropIndex" => {
                Self::DropIndex { collection: collection()?, name: request.get_str("name").ok().map(str::to_owned) }
            }
            other => return Err(Error::store(format!("an unknown operation of the store : {other}"))),
        })
    }
}

impl Reply {
    /// The reply as a document, as a server answers an agent.
    #[must_use]
    pub fn to_document(&self) -> Document {
        match self {
            Self::Unit => doc! { "reply": "unit" },
            Self::Documents(found) => doc! { "reply": "documents", "documents": documents(found) },
            Self::One(found) => doc! { "reply": "one", "document": optional_document(found.as_ref()) },
            Self::Inserted(ids) => doc! { "reply": "inserted", "ids": ids.clone() },
            Self::Updated { matched, modified, upserted } => doc! {
                "reply": "updated", "matched": i64::try_from(*matched).unwrap_or(i64::MAX),
                "modified": i64::try_from(*modified).unwrap_or(i64::MAX), "upserted": upserted.clone().map_or(Bson::Null, |id| doc! { "id": id }.into()),
            },
            Self::Deleted(count) => doc! { "reply": "deleted", "count": i64::try_from(*count).unwrap_or(i64::MAX) },
            Self::Count(count) => doc! { "reply": "count", "count": i64::try_from(*count).unwrap_or(i64::MAX) },
            Self::Values(values) => doc! { "reply": "values", "values": values.clone() },
            Self::Names(names) => doc! { "reply": "names", "names": names.clone() },
        }
    }

    /// The reply a server sent.
    ///
    /// # Errors
    ///
    /// An answer which is no reply.
    pub fn from_document(answer: &Document) -> Result<Self> {
        let fields = Fields(answer);
        let count = |name: &str| fields.number(name).and_then(|count| u64::try_from(count).ok()).unwrap_or(0);
        Ok(match fields.text("reply")?.as_str() {
            "unit" => Self::Unit,
            "documents" => Self::Documents(fields.documents("documents")?),
            "one" => Self::One(fields.optional_document("document")),
            "inserted" => Self::Inserted(answer.get_array("ids").cloned().unwrap_or_default()),
            "updated" => Self::Updated {
                matched: count("matched"),
                modified: count("modified"),
                upserted: answer.get_document("upserted").ok().and_then(|upserted| upserted.get("id").cloned()),
            },
            "deleted" => Self::Deleted(count("count")),
            "count" => Self::Count(count("count")),
            "values" => Self::Values(answer.get_array("values").cloned().unwrap_or_default()),
            "names" => Self::Names(
                answer
                    .get_array("names")
                    .map(|names| names.iter().filter_map(|name| name.as_str().map(str::to_owned)).collect())
                    .unwrap_or_default(),
            ),
            other => return Err(Error::store(format!("an unknown reply of the store : {other}"))),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_operation_goes_through_a_document_and_back() {
        let operations = vec![
            Operation::Ping,
            Operation::Info,
            Operation::ListCollections,
            Operation::CreateCollection { collection: "c".into() },
            Operation::DropCollection { collection: "c".into() },
            Operation::DropDatabase,
            Operation::Find {
                collection: "c".into(),
                spec: FindSpec {
                    filter: doc! { "a": 1 },
                    sort: Some(doc! { "b": -1 }),
                    projection: Some(doc! { "a": 1 }),
                    skip: Some(2),
                    limit: Some(-5),
                    max_time: Some(Duration::from_millis(1500)),
                },
            },
            Operation::Find { collection: "c".into(), spec: FindSpec::default() },
            Operation::Count {
                collection: "c".into(),
                filter: doc! {},
                skip: Some(1),
                limit: Some(10),
                max_time: Some(Duration::from_millis(250)),
            },
            Operation::Count { collection: "c".into(), filter: doc! {}, skip: None, limit: None, max_time: None },
            Operation::EstimatedCount { collection: "c".into() },
            Operation::Distinct { collection: "c".into(), field: "a.b".into(), filter: doc! { "x": 1 } },
            Operation::Aggregate { collection: "c".into(), pipeline: vec![doc! { "$match": {} }], max_time: None },
            Operation::Insert { collection: "c".into(), documents: vec![doc! { "_id": 1 }], ordered: false },
            Operation::Update {
                collection: "c".into(),
                filter: doc! {},
                update: UpdateModifications::Pipeline(vec![doc! { "$set": { "a": 1 } }]),
                multi: true,
                upsert: false,
            },
            Operation::Replace { collection: "c".into(), filter: doc! {}, replacement: doc! { "a": 1 }, upsert: true },
            Operation::Delete { collection: "c".into(), filter: doc! { "a": 1 }, multi: false },
            Operation::FindAndModify {
                collection: "c".into(),
                filter: doc! {},
                modify: Modify::Update(doc! { "$inc": { "n": 1 } }.into()),
                sort: Some(doc! { "n": 1 }),
                projection: None,
                upsert: true,
                return_new: true,
            },
            Operation::FindAndModify {
                collection: "c".into(),
                filter: doc! {},
                modify: Modify::Delete,
                sort: None,
                projection: Some(doc! { "a": 1 }),
                upsert: false,
                return_new: false,
            },
            Operation::CreateIndexes {
                collection: "c".into(),
                indexes: vec![doc! { "key": { "a": 1 }, "name": "a_1" }],
            },
            Operation::ListIndexes { collection: "c".into() },
            Operation::DropIndex { collection: "c".into(), name: Some("a_1".into()) },
            Operation::DropIndex { collection: "c".into(), name: None },
        ];
        for operation in operations {
            let document = operation.to_document();
            assert_eq!(Operation::from_document(&document).expect("an operation"), operation, "{document}");
        }
        assert!(Operation::from_document(&doc! { "op": "nothing" }).is_err());
    }

    #[test]
    fn every_reply_goes_through_a_document_and_back() {
        let replies = vec![
            Reply::Unit,
            Reply::Documents(vec![doc! { "a": 1 }]),
            Reply::One(None),
            Reply::One(Some(doc! { "a": 1 })),
            Reply::Inserted(vec![Bson::Int32(1)]),
            Reply::Updated { matched: 2, modified: 1, upserted: Some(Bson::Null) },
            Reply::Updated { matched: 0, modified: 0, upserted: None },
            Reply::Deleted(3),
            Reply::Count(4),
            Reply::Values(vec![Bson::String("x".into())]),
            Reply::Names(vec!["a".into(), "b".into()]),
        ];
        for reply in replies {
            assert_eq!(Reply::from_document(&reply.to_document()).expect("a reply"), reply);
        }
    }
}
