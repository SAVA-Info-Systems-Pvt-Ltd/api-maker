//! The collections the stages of an aggregation name besides the one it runs on. MongoDB reads them, or writes one, by
//! itself : no call of API Maker tells of their rows.

use std::collections::BTreeSet;

use bson::{Bson, Document};

use crate::cache::{Counter, Place};
use crate::request::AmData;

/// A collection, as a stage names it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Named {
    /// Its database : none for the one the pipeline runs in.
    pub(crate) database: Option<String>,
    /// Its own name.
    pub(crate) collection: String,
}

impl Named {
    /// `orders`, or `{ db, coll }`.
    fn by(value: &Bson) -> Option<Self> {
        match value {
            Bson::String(collection) => Some(Self { database: None, collection: collection.clone() }),
            Bson::Document(names) => {
                let name = |key: &str| names.get_str(key).ok().map(str::to_owned);
                Some(Self { database: name("db"), collection: name("coll")? })
            }
            _ => None,
        }
    }

    /// Its database, for a request which runs the pipeline.
    pub(super) fn database<'a>(&'a self, am: &'a AmData) -> &'a str {
        self.database.as_deref().unwrap_or_else(|| am.common.base_param("dbUser"))
    }

    /// The counters of its changes, for a request whose tables are at `place`.
    pub(super) fn counters(&self, am: &AmData, place: &Place) -> Vec<Counter> {
        // (No database of MongoDB goes by another name.)
        place.counters(self.database(am), &self.collection)
    }
}

/// The collections a pipeline reads besides its own (`$lookup`, `$graphLookup`, `$unionWith`), wherever such a stage is : a
/// stage can have pipelines of its own (`$facet`, `$lookup`, `$unionWith`).
pub(crate) fn read_by(pipeline: &[Document]) -> BTreeSet<Named> {
    fn look(stage: &Document, found: &mut BTreeSet<Named>) {
        for (name, value) in stage {
            let named = match name.as_str() {
                "$lookup" | "$graphLookup" => value.as_document().and_then(|stage| stage.get("from")),
                "$unionWith" => Some(value),
                _ => None,
            };
            found.extend(named.and_then(Named::by));
            look_inside(value, found);
        }
    }
    fn look_inside(value: &Bson, found: &mut BTreeSet<Named>) {
        match value {
            Bson::Document(stage) => look(stage, found),
            Bson::Array(stages) => stages.iter().for_each(|stage| look_inside(stage, found)),
            _ => {}
        }
    }
    let mut found = BTreeSet::new();
    pipeline.iter().for_each(|stage| look(stage, &mut found));
    found
}

/// The collection a pipeline writes (`$out`, `$merge`). MongoDB takes such a stage as the last one alone.
pub(crate) fn written_by(pipeline: &[Document]) -> Option<Named> {
    let last = pipeline.last()?;
    let into = last.get("$out").or_else(|| {
        let merge = last.get("$merge")?;
        Some(merge.as_document().and_then(|merge| merge.get("into")).unwrap_or(merge))
    });
    Named::by(into?)
}

#[cfg(test)]
mod tests {
    use bson::doc;

    use super::*;

    fn here(collection: &str) -> Named {
        Named { database: None, collection: collection.to_owned() }
    }

    #[test]
    fn a_pipeline_reads_the_collections_its_stages_name_at_any_depth() {
        let of = |stage: Document, wanted: &[&str]| {
            let pipeline = [doc! { "$match": { "from": "nobody", "coll": "nobody" } }, stage];
            let wanted: BTreeSet<Named> = wanted.iter().map(|name| here(name)).collect();
            assert_eq!(read_by(&pipeline), wanted, "{pipeline:?}");
        };
        of(
            doc! { "$lookup": { "from": "customers", "localField": "a", "foreignField": "b", "as": "c" } },
            &["customers"],
        );
        of(doc! { "$graphLookup": { "from": "people", "startWith": "$boss", "as": "bosses" } }, &["people"]);
        of(doc! { "$unionWith": "archive" }, &["archive"]);
        of(doc! { "$unionWith": { "coll": "archive" } }, &["archive"]);
        // Pipelines inside stages, and inside the ones of these.
        let cities = || doc! { "$lookup": { "from": "cities", "pipeline": [{ "$unionWith": "towns" }], "as": "c" } };
        of(
            doc! { "$lookup": { "from": "customers", "pipeline": [cities()], "as": "c" } },
            &["customers", "cities", "towns"],
        );
        of(doc! { "$unionWith": { "coll": "archive", "pipeline": [cities()] } }, &["archive", "cities", "towns"]);
        of(doc! { "$facet": { "a": [cities()], "b": [{ "$unionWith": "archive" }] } }, &["archive", "cities", "towns"]);
        // Rows which are written in the pipeline, instead of a collection.
        let written = || doc! { "$documents": [{ "a": 1 }] };
        of(doc! { "$lookup": { "pipeline": [written(), cities()], "as": "c" } }, &["cities", "towns"]);
        of(doc! { "$unionWith": { "pipeline": [written()] } }, &[]);
        // What reads no other collection, and what MongoDB refuses.
        of(doc! { "$group": { "_id": "$from", "coll": { "$sum": 1 } } }, &[]);
        of(doc! { "$merge": "copy" }, &[]);
        of(doc! { "$lookup": { "from": 7, "as": "c" }, "$unionWith": ["archive"], "$graphLookup": "people" }, &[]);
        assert_eq!(read_by(&[]), BTreeSet::new());
    }

    #[test]
    fn a_collection_of_another_database_is_named_with_it() {
        let there = || Named { database: Some("history".to_owned()), collection: "orders".to_owned() };
        let names = || doc! { "db": "history", "coll": "orders" };
        assert_eq!(read_by(&[doc! { "$lookup": { "from": names(), "as": "o" } }]), BTreeSet::from([there()]));
        assert_eq!(read_by(&[doc! { "$unionWith": names() }, doc! { "$unionWith": "orders" }]).len(), 2);
        assert_eq!(written_by(&[doc! { "$out": names() }]), Some(there()));
        assert_eq!(written_by(&[doc! { "$merge": { "into": names(), "on": "_id" } }]), Some(there()));
    }

    #[test]
    fn a_pipeline_writes_the_collection_its_last_stage_names() {
        let lookup = || doc! { "$lookup": { "from": "customers", "as": "c" } };
        for stage in [
            doc! { "$out": "copy" },
            doc! { "$merge": "copy" },
            doc! { "$merge": { "into": "copy", "whenMatched": [{ "$set": { "seen": true } }] } },
        ] {
            assert_eq!(written_by(&[lookup(), stage.clone()]), Some(here("copy")), "{stage}");
            // (MongoDB refuses it.)
            assert_eq!(written_by(&[stage, lookup()]), None);
        }
        assert_eq!(written_by(&[lookup()]), None);
        assert_eq!(written_by(&[doc! { "$merge": { "on": "_id" } }]), None);
        assert_eq!(written_by(&[]), None);
    }
}
