//! The options and the results of operations, named as the `mongodb` crate names them.
//!
//! The options are the driver's own types (plain data) ; the results are this crate's, with the driver's field
//! names (`inserted_id`, `matched_count`, `modified_count`, `upserted_id`, `deleted_count`, `inserted_ids`).

pub use mongodb::IndexModel;
pub use mongodb::options::{IndexOptions, ReturnDocument, UpdateOptions};

use bson::{Bson, Document};

/// The specification of an index as `listIndexes` gives it (`{ v: 2, key: { … }, name: "…", unique: true, … }`).
///
/// # Errors
///
/// An index model the driver can not write (never, for the models API Maker makes).
pub fn index_spec(model: &IndexModel) -> crate::Result<Document> {
    let mut spec = Document::new();
    spec.insert("v", 2);
    spec.insert("key", model.keys.clone());
    let name = model
        .options
        .as_ref()
        .and_then(|options| options.name.clone())
        .unwrap_or_else(|| default_index_name(&model.keys));
    spec.insert("name", name);
    if let Some(options) = &model.options {
        if let Some(unique) = options.unique {
            spec.insert("unique", unique);
        }
        if let Some(sparse) = options.sparse {
            spec.insert("sparse", sparse);
        }
        if let Some(expire) = options.expire_after {
            spec.insert("expireAfterSeconds", i64::try_from(expire.as_secs()).unwrap_or(i64::MAX));
        }
        if let Some(filter) = &options.partial_filter_expression {
            spec.insert("partialFilterExpression", filter.clone());
        }
        if options.weights.is_some() || options.default_language.is_some() || options.collation.is_some() {
            return Err(crate::Error::new(
                crate::ErrorKind::Unsupported(
                    "text indexes and collations need MongoDB as the store of API Maker".to_owned(),
                ),
                &[],
            ));
        }
    }
    Ok(spec)
}

/// The name MongoDB gives an index : its fields and directions joined (`a_1_b_-1`).
#[must_use]
pub fn default_index_name(keys: &Document) -> String {
    keys.iter()
        .map(|(path, direction)| {
            let direction = match direction {
                Bson::Int32(value) => value.to_string(),
                Bson::Int64(value) => value.to_string(),
                Bson::Double(value) if value.fract() == 0.0 && value.abs() < 1e15 => format!("{value}"),
                Bson::String(value) => value.clone(),
                other => other.to_string(),
            };
            format!("{path}_{direction}")
        })
        .collect::<Vec<_>>()
        .join("_")
}

/// The results of the operations.
pub mod results {
    use std::collections::HashMap;

    use bson::Bson;

    /// What `insert_one` gives.
    #[derive(Debug, Clone, PartialEq)]
    pub struct InsertOneResult {
        /// The `_id` of the document (made when it had none).
        pub inserted_id: Bson,
    }

    /// What `insert_many` gives.
    #[derive(Debug, Clone, PartialEq)]
    pub struct InsertManyResult {
        /// The `_id` of each document, by its place.
        pub inserted_ids: HashMap<usize, Bson>,
    }

    /// What `update_one`, `update_many` and `replace_one` give.
    #[derive(Debug, Clone, PartialEq)]
    pub struct UpdateResult {
        /// How many documents the filter matched.
        pub matched_count: u64,
        /// How many of them changed.
        pub modified_count: u64,
        /// The `_id` of the document an upsert inserted.
        pub upserted_id: Option<Bson>,
    }

    /// What `delete_one` and `delete_many` give.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct DeleteResult {
        /// How many documents were deleted.
        pub deleted_count: u64,
    }

    /// What `create_index` gives.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct CreateIndexResult {
        /// The name of the index.
        pub index_name: String,
    }

    /// What `create_indexes` gives.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct CreateIndexesResult {
        /// The names of the indexes.
        pub index_names: Vec<String>,
    }

    /// Makes the map of the ids of an `insert_many`.
    #[must_use]
    pub fn inserted(ids: Vec<Bson>) -> InsertManyResult {
        InsertManyResult { inserted_ids: ids.into_iter().enumerate().collect() }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use bson::doc;

    use super::*;

    #[test]
    fn an_index_model_is_written_as_list_indexes_gives_it() {
        let model = IndexModel::builder()
            .keys(doc! { "user": 1, "createdAt": -1 })
            .options(
                IndexOptions::builder()
                    .unique(true)
                    .expire_after(Duration::from_secs(0))
                    .partial_filter_expression(doc! { "name": { "$exists": true } })
                    .build(),
            )
            .build();
        assert_eq!(
            index_spec(&model).expect("a spec"),
            doc! {
                "v": 2, "key": { "user": 1, "createdAt": -1 }, "name": "user_1_createdAt_-1", "unique": true,
                "expireAfterSeconds": 0_i64, "partialFilterExpression": { "name": { "$exists": true } },
            }
        );
        let named = IndexModel::builder()
            .keys(doc! { "a": 1 })
            .options(IndexOptions::builder().name("mine".to_owned()).build())
            .build();
        assert_eq!(index_spec(&named).expect("a spec").get_str("name").ok(), Some("mine"));
    }
}
