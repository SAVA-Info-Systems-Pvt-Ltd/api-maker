//! The collections the stages of an aggregation name besides the one it runs on. MongoDB reads them, or writes one, by
//! itself : no call of API Maker tells of their rows.
//!
//! And the stages MongoDB takes as the first one only ([`First`]) : a stage of API Maker (the condition of an owner, a
//! projection without the hidden columns) is never put in front of those.

use std::collections::BTreeSet;

use bson::{Bson, Document};

use super::flat::is_logical;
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
    pub(super) fn by(value: &Bson) -> Option<Self> {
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

/// What a stage gives which MongoDB takes as the first one of a pipeline only.
///
/// A server names every stage it knows (`metrics.aggStageCounters` of `serverStatus`), and says of each whether it takes it
/// behind another one : a test asks it. One which is not known here is refused by MongoDB behind a stage of API Maker, so
/// nothing is told by it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum First {
    /// Rows of the collection, which the stage finds by itself : the ones close to a place, the ones a search finds.
    Rows,
    /// How many rows a search finds, and in which groups.
    Counts,
    /// What MongoDB knows of the collection, or of itself : the number of its rows, its indexes. No value of a row is in it.
    Known,
    /// What others ask for and write, with the values : the questions a plan is kept of, the changes of rows.
    Others,
}

impl First {
    /// `None` for a stage which can be anywhere.
    pub(crate) fn of(stage: &str) -> Option<Self> {
        Some(match stage {
            // (`$searchBeta` is the first name of `$search`.)
            "$geoNear" | "$search" | "$searchBeta" | "$vectorSearch" | "$rankFusion" | "$scoreFusion" => Self::Rows,
            "$searchMeta" => Self::Counts,
            // (MongoDB takes the last five for no collection of rows : its own words say so, when nothing is in front.)
            "$collStats"
            | "$indexStats"
            | "$listSearchIndexes"
            | "$listCatalog"
            | "$documents"
            | "$listClusterCatalog"
            | "$listLocalSessions"
            | "$listSessions"
            | "$shardedDataDistribution" => Self::Known,
            "$planCacheStats"
            | "$changeStream"
            | "$currentOp"
            | "$listSampledQueries"
            | "$querySettings"
            | "$queryStats" => Self::Others,
            _ => return None,
        })
    }
}

/// Whether a stage searches the text of the rows (`{ $match: { $text: … } }`) : MongoDB takes this `$match` as the first stage
/// only.
pub(crate) fn searches_text(stage: &Document) -> bool {
    fn asks(condition: &Bson) -> bool {
        match condition {
            Bson::Document(condition) => {
                condition.iter().any(|(name, value)| name == "$text" || (is_logical(name) && asks(value)))
            }
            Bson::Array(conditions) => conditions.iter().any(asks),
            _ => false,
        }
    }
    stage.get("$match").is_some_and(asks)
}

#[cfg(test)]
mod tests {
    use bson::doc;

    use super::*;

    #[test]
    fn a_search_of_text_is_found_in_every_condition() {
        let text = || doc! { "$text": { "$search": "tea" } };
        for (condition, wanted) in [
            (text(), true),
            (doc! { "a": 1, "$text": { "$search": "tea" } }, true),
            (doc! { "$and": [{ "a": 1 }, { "$or": [text()] }] }, true),
            (doc! { "a": 1 }, false),
            // A column with a name like it, a value which looks like one.
            (doc! { "text": "tea", "a": { "$eq": { "$text": 1 } } }, false),
        ] {
            assert_eq!(searches_text(&doc! { "$match": condition.clone() }), wanted, "{condition}");
        }
        assert!(!searches_text(&doc! { "$project": { "$text": 1 } }));
        assert!(!searches_text(&doc! {}));
    }

    /// The server itself is asked for each stage it knows : behind another one it refuses the ones which have to be the first, and
    /// those have to be known here. (The searches answer on Atlas only, whatever is in front of them.)
    #[tokio::test]
    async fn every_stage_a_server_takes_first_only_is_known() {
        let Ok(server) = std::env::var("AM_TEST_MONGODB") else { return };
        let client = mongodb::Client::with_uri_str(&server).await.expect("a client");
        let status =
            client.database("admin").run_command(doc! { "serverStatus": 1 }).await.expect("the server says it");
        let counters = status.get_document("metrics").and_then(|metrics| metrics.get_document("aggStageCounters"));
        let stages: Vec<&String> =
            counters.expect("the stages it knows").keys().filter(|stage| !stage.starts_with("$_")).collect();
        assert!(stages.len() > 40, "{stages:?}");

        let rows = client.database(&format!("am_first_stages_{}", std::process::id())).collection::<Document>("rows");
        rows.insert_one(doc! { "a": 1 }).await.expect("a row");
        let near = doc! { "near": { "type": "Point", "coordinates": [1, 1] }, "distanceField": "far", "key": "place" };
        let mut unknown = Vec::new();
        for stage in stages {
            for given in [doc! {}, near.clone()] {
                let pipeline = [doc! { "$project": { "b": 0 } }, doc! { stage: given }];
                let Err(refused) = rows.aggregate(pipeline).await else { continue };
                let words = refused.to_string();
                let first_only =
                    ["valid as the first stage", "was not the first stage", "{aggregate: 1}", "only be run against"];
                if first_only.iter().any(|part| words.contains(part)) && First::of(stage).is_none() {
                    unknown.push(format!("{stage} : {words}"));
                }
            }
        }
        let text = [doc! { "$project": { "b": 0 } }, doc! { "$match": { "$text": { "$search": "x" } } }];
        let refused =
            rows.aggregate(text).await.map(|_| ()).expect_err("a search of text behind another stage").to_string();
        client.database(rows.namespace().db.as_str()).drop().await.expect("dropped");
        assert!(unknown.is_empty(), "{unknown:#?}");
        assert!(refused.contains("first pipeline stage"), "{refused}");
    }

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
