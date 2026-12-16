//! Aggregation pipelines : `$match` `$group` `$sort` `$limit` `$skip` `$count` `$facet` `$project` `$addFields`
//! (`$set`) `$unset` `$unwind` `$lookup` `$unionWith` `$replaceRoot` (`$replaceWith`) `$sortByCount`, and the
//! accumulators `$sum` `$avg` `$min` `$max` `$first` `$last` `$push` `$addToSet` `$count` `$mergeObjects`
//! `$stdDevPop` `$stdDevSamp`.
//!
//! A stage this crate does not run is refused with [`Error::Unsupported`] : « This stage needs MongoDB as the store
//! of API Maker : $graphLookup. ». The documents of other collections (`$lookup`, `$unionWith`) come from a
//! [`Source`].

use std::cmp::Ordering;

use bson::{Bson, Document};

use crate::expr::{self, Expression, Variables};
use crate::filter::Filter;
use crate::number::{self, Number};
use crate::order::{compare, equal};
use crate::projection::{AddFields, Kind, Projection, unset_projection};
use crate::sort::Sort;
use crate::{Error, Result};

/// Where a pipeline finds the documents of other collections.
pub trait Source {
    /// The documents of a collection which match a filter, in the order of the collection.
    ///
    /// # Errors
    ///
    /// What the store says when it can not read them.
    fn find(&self, collection: &str, filter: &Document) -> Result<Vec<Document>>;
}

/// A source which has no other collection : `$lookup` and `$unionWith` find nothing.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoSource;

impl Source for NoSource {
    fn find(&self, _collection: &str, _filter: &Document) -> Result<Vec<Document>> {
        Ok(Vec::new())
    }
}

/// A parsed pipeline.
#[derive(Debug, Clone, Default)]
pub struct Pipeline {
    stages: Vec<Stage>,
}

#[derive(Debug, Clone)]
enum Stage {
    Match(Filter, Document),
    Project(Projection),
    AddFields(AddFields),
    Unset(Projection),
    /// `later_wins` : run by MongoDB's engine of slot-based plans (at the start of the pipeline), where `$min` and
    /// `$max` keep the later of two equal values ; the classic engine keeps the first.
    Group {
        id: Expression,
        fields: Vec<(String, AccumulatorKind, Expression)>,
        later_wins: bool,
    },
    Sort(Sort),
    Limit(usize),
    Skip(usize),
    Count(String),
    Facet(Vec<(String, Pipeline)>),
    Unwind {
        parts: Vec<String>,
        include_index: Option<String>,
        preserve: bool,
    },
    Lookup(Box<Lookup>),
    UnionWith {
        collection: String,
        pipeline: Pipeline,
    },
    ReplaceRoot(Expression),
}

#[derive(Debug, Clone)]
struct Lookup {
    from: String,
    local: Option<Vec<String>>,
    foreign: Option<String>,
    output: String,
    lets: Vec<(String, Expression)>,
    pipeline: Pipeline,
    /// Run as MongoDB's classic engine runs a `$lookup` which is not at the start of the pipeline (after a stage its
    /// engine of slot-based plans does not take) : `undefined` in the local field is refused. At the start, it
    /// matches `undefined`.
    classic: bool,
}

impl Pipeline {
    /// Parses the stages of a pipeline.
    ///
    /// # Errors
    ///
    /// A stage MongoDB refuses as written ; a stage this crate does not run.
    pub fn parse(stages: &[Document]) -> Result<Self> {
        let mut parsed = Vec::with_capacity(stages.len());
        for stage in stages {
            parsed.extend(parse_stage(stage)?);
        }
        Ok(Self { stages: optimize(parsed)? })
    }

    /// The filter of the first stage when it is a `$match` : what the store can answer with an index.
    #[must_use]
    pub fn leading_match(&self) -> Option<&Document> {
        match self.stages.first() {
            Some(Stage::Match(_, document)) => Some(document),
            _ => None,
        }
    }

    /// The pipeline without its first stage (after the store answered its `$match`).
    #[must_use]
    pub fn without_first(&self) -> Self {
        Self { stages: self.stages.iter().skip(1).cloned().collect() }
    }

    /// Runs the pipeline on documents.
    ///
    /// # Errors
    ///
    /// What a stage refuses while it runs (an expression which fails…), or what the source says.
    pub fn run(&self, input: Vec<Document>, source: &dyn Source, variables: &Variables) -> Result<Vec<Document>> {
        let mut documents = input;
        for stage in &self.stages {
            documents = run_stage(stage, documents, source, variables)?;
        }
        Ok(documents)
    }

    /// Runs the pipeline of an update on its one document.
    ///
    /// # Errors
    ///
    /// What a stage refuses ; a stage which gives no document.
    pub fn run_one(&self, document: Document, variables: &Variables) -> Result<Document> {
        let mut out = self.run(vec![document], &NoSource, variables)?;
        if out.len() != 1 {
            return Err(Error::bad_value("an update made of a pipeline must give back one document"));
        }
        Ok(out.remove(0))
    }
}

// ───────────────────────────────────────────── optimization ─────────────────────────────────────────────

/// MongoDB's optimization of a pipeline, where it changes what is evaluated : the conditions of a `$match` move
/// before the stages they do not depend on (`$sort`, `$addFields`, `$project`, `$unset`, `$unwind`, `$lookup`), and
/// two `$match` in a row are one. Expressions of the stages they pass are then evaluated for fewer documents (an
/// expression which would fail on a document the `$match` leaves out does not fail), and the store reads the first
/// `$match` with its indexes.
fn optimize(mut stages: Vec<Stage>) -> Result<Vec<Stage>> {
    // Every change moves a condition earlier or joins two stages : the loop ends.
    'again: loop {
        for at in 1..stages.len() {
            if let (Stage::Match(_, first), Stage::Match(_, second)) = (&stages[at - 1], &stages[at]) {
                let mut joined = conjuncts(first);
                joined.extend(conjuncts(second));
                let document = rebuild(joined);
                stages[at - 1] = Stage::Match(Filter::parse(&document)?, document);
                stages.remove(at);
                continue 'again;
            }
        }
        for at in 1..stages.len() {
            let Stage::Match(_, document) = &stages[at] else { continue };
            let (moving, staying): (Vec<Document>, Vec<Document>) = conjuncts(document)
                .into_iter()
                .partition(|conjunct| independent(&stages[at - 1], &conjunct_paths(conjunct)));
            if moving.is_empty() {
                continue;
            }
            let moved = rebuild(moving);
            if staying.is_empty() {
                stages.remove(at);
            } else {
                let kept = rebuild(staying);
                stages[at] = Stage::Match(Filter::parse(&kept)?, kept);
            }
            stages.insert(at - 1, Stage::Match(Filter::parse(&moved)?, moved));
            continue 'again;
        }
        // A `$lookup` after a stage MongoDB's engine of slot-based plans does not take runs in its classic engine.
        let mut prefix_pushed = true;
        for stage in &mut stages {
            match stage {
                Stage::Lookup(lookup) => lookup.classic = !prefix_pushed,
                Stage::Group { later_wins, .. } => *later_wins = prefix_pushed,
                Stage::Match(..)
                | Stage::Sort(_)
                | Stage::Skip(_)
                | Stage::Limit(_)
                | Stage::Project(_)
                | Stage::Unset(_) => {}
                _ => prefix_pushed = false,
            }
        }
        return Ok(stages);
    }
}

/// The conditions of a filter which hold together : each field of its top level, and of its `$and`.
fn conjuncts(filter: &Document) -> Vec<Document> {
    let mut out = Vec::with_capacity(filter.len());
    for (name, value) in filter {
        if name == "$and"
            && let Bson::Array(entries) = value
            && entries.iter().all(|entry| matches!(entry, Bson::Document(_)))
        {
            for entry in entries {
                if let Bson::Document(entry) = entry {
                    out.extend(conjuncts(entry));
                }
            }
            continue;
        }
        let mut single = Document::new();
        single.insert(name.clone(), value.clone());
        out.push(single);
    }
    out
}

/// A filter of conditions which hold together.
fn rebuild(conjuncts: Vec<Document>) -> Document {
    let mut merged = Document::new();
    let mut repeated = false;
    for conjunct in &conjuncts {
        for (name, value) in conjunct {
            if merged.contains_key(name) {
                repeated = true;
            }
            merged.insert(name.clone(), value.clone());
        }
    }
    if !repeated {
        return merged;
    }
    let mut document = Document::new();
    document.insert("$and", conjuncts.into_iter().map(Bson::Document).collect::<Vec<_>>());
    document
}

/// The paths a condition reads ; `None` for the whole document.
fn conjunct_paths(conjunct: &Document) -> Option<Vec<String>> {
    let mut out = Vec::new();
    for (name, value) in conjunct {
        match name.as_str() {
            "$and" | "$or" | "$nor" => {
                let Bson::Array(entries) = value else { return None };
                for entry in entries {
                    let Bson::Document(entry) = entry else { return None };
                    out.extend(conjunct_paths(entry)?);
                }
            }
            "$expr" => out.extend(expr::parse(value).ok()?.paths()?),
            "$comment" | "$alwaysTrue" | "$alwaysFalse" => {}
            other if other.starts_with('$') => return None,
            path => out.push(path.to_owned()),
        }
    }
    Some(out)
}

/// Whether one path is the other, or inside it.
fn related(left: &str, right: &str) -> bool {
    left == right || left.starts_with(&format!("{right}.")) || right.starts_with(&format!("{left}."))
}

/// Whether a condition on these paths matches the same documents before a stage as after it.
fn independent(stage: &Stage, paths: &Option<Vec<String>>) -> bool {
    let Some(paths) = paths else { return matches!(stage, Stage::Sort(_)) };
    match stage {
        Stage::Sort(_) => true,
        Stage::AddFields(add) => paths.iter().all(|path| add.keeps(path)),
        Stage::Project(projection) | Stage::Unset(projection) => paths.iter().all(|path| projection.keeps(path)),
        Stage::Unwind { parts, include_index, .. } => {
            let unwound = parts.join(".");
            paths.iter().all(|path| {
                !related(path, &unwound) && include_index.as_ref().is_none_or(|index| !related(path, index))
            })
        }
        Stage::Lookup(lookup) => paths.iter().all(|path| !related(path, &lookup.output)),
        _ => false,
    }
}

fn unsupported_stage(name: &str) -> Error {
    Error::unsupported("stage", name)
}

#[allow(clippy::too_many_lines)]
fn parse_stage(stage: &Document) -> Result<Vec<Stage>> {
    if stage.len() != 1 {
        return Err(Error::location(40323, "A pipeline stage specification object must contain exactly one field."));
    }
    let Some((name, argument)) = stage.iter().next() else {
        return Err(Error::location(40323, "A pipeline stage specification object must contain exactly one field."));
    };
    Ok(vec![match name.as_str() {
        "$match" => {
            let Bson::Document(filter) = argument else {
                return Err(Error::location(15959, "the match filter must be an expression in an object"));
            };
            Stage::Match(Filter::parse(filter)?, filter.clone())
        }
        "$project" => {
            let Bson::Document(spec) = argument else {
                return Err(Error::location(15969, "$project specification must be an object"));
            };
            Stage::Project(Projection::parse(spec, Kind::Project)?)
        }
        "$addFields" | "$set" => {
            let Bson::Document(spec) = argument else {
                return Err(Error::location(
                    40272,
                    format!("{name} specification stage must be an object, got {}", crate::order::type_name(argument)),
                ));
            };
            Stage::AddFields(AddFields::parse(spec)?)
        }
        "$unset" => Stage::Unset(unset_projection(argument)?),
        "$group" => {
            let Bson::Document(spec) = argument else {
                return Err(Error::location(15947, "a group's fields must be specified in an object"));
            };
            let Some(id) = spec.get("_id") else {
                return Err(Error::location(15955, "a group specification must include an _id"));
            };
            let id = expr::parse(id)?;
            let mut fields = Vec::with_capacity(spec.len());
            for (field, accumulator) in spec {
                if field == "_id" {
                    continue;
                }
                if field.contains('.') {
                    return Err(Error::location(40236, format!("The field name '{field}' cannot contain '.'")));
                }
                let Bson::Document(accumulator) = accumulator else {
                    return Err(Error::location(40234, format!("The field '{field}' must be an accumulator object")));
                };
                if accumulator.len() != 1 {
                    return Err(Error::location(40238, format!("The field '{field}' must specify one accumulator")));
                }
                let Some((operator, argument)) = accumulator.iter().next() else { continue };
                let kind = match operator.as_str() {
                    "$sum" => AccumulatorKind::Sum,
                    "$avg" => AccumulatorKind::Avg,
                    "$min" => AccumulatorKind::Min,
                    "$max" => AccumulatorKind::Max,
                    "$first" => AccumulatorKind::First,
                    "$last" => AccumulatorKind::Last,
                    "$push" => AccumulatorKind::Push,
                    "$addToSet" => AccumulatorKind::AddToSet,
                    "$mergeObjects" => AccumulatorKind::MergeObjects,
                    "$stdDevPop" => AccumulatorKind::StdDevPop,
                    "$stdDevSamp" => AccumulatorKind::StdDevSamp,
                    "$count" => {
                        if !matches!(argument, Bson::Document(arguments) if arguments.is_empty()) {
                            return Err(Error::location(5_424_800, "$count expects an empty object as its argument"));
                        }
                        fields.push((field.clone(), AccumulatorKind::Sum, Expression::Constant(Bson::Int32(1))));
                        continue;
                    }
                    "$accumulator" | "$topN" | "$top" | "$bottom" | "$bottomN" | "$firstN" | "$lastN" | "$maxN"
                    | "$minN" | "$median" | "$percentile" => {
                        return Err(Error::unsupported("accumulator", operator.clone()));
                    }
                    other => return Err(Error::location(15952, format!("unknown group operator '{other}'"))),
                };
                fields.push((field.clone(), kind, expr::parse(argument)?));
            }
            Stage::Group { id, fields, later_wins: true }
        }
        "$sort" => {
            let Bson::Document(spec) = argument else {
                return Err(Error::location(15973, "the $sort key specification must be an object"));
            };
            if spec.is_empty() {
                return Err(Error::location(15976, "$sort stage must have at least one sort key"));
            }
            let sort = Sort::parse(spec)?;
            if sort.natural().is_some() {
                return Err(unsupported_stage("$sort by $natural"));
            }
            Stage::Sort(sort)
        }
        "$limit" => {
            let limit = whole_number(argument)
                .ok_or_else(|| Error::location(15957, "the limit must be specified as a number"))?;
            if limit <= 0 {
                return Err(Error::location(15958, "the limit must be positive"));
            }
            Stage::Limit(usize::try_from(limit).unwrap_or(usize::MAX))
        }
        "$skip" => {
            let skip =
                whole_number(argument).ok_or_else(|| Error::location(15972, "Argument to $skip must be a number."))?;
            if skip < 0 {
                return Err(Error::location(
                    5_107_200,
                    format!("invalid argument to $skip stage: Expected a non-negative number in: $skip: {skip}"),
                ));
            }
            Stage::Skip(usize::try_from(skip).unwrap_or(usize::MAX))
        }
        "$count" => {
            let Bson::String(field) = argument else {
                return Err(Error::location(40156, "the count field must be a non-empty string"));
            };
            if field.is_empty() {
                return Err(Error::location(40157, "the count field must be a non-empty string"));
            }
            if field.starts_with('$') {
                return Err(Error::location(40158, "the count field cannot be a $-prefixed path"));
            }
            if field.contains('.') {
                return Err(Error::location(40160, "the count field cannot contain '.'"));
            }
            Stage::Count(field.clone())
        }
        "$facet" => {
            let Bson::Document(facets) = argument else {
                return Err(Error::location(40169, "the $facet specification must be a non-empty object"));
            };
            if facets.is_empty() {
                return Err(Error::location(40169, "the $facet specification must be a non-empty object"));
            }
            let mut parsed = Vec::with_capacity(facets.len());
            for (field, stages) in facets {
                let Bson::Array(stages) = stages else {
                    return Err(Error::location(
                        40170,
                        format!(
                            "arguments to $facet must be arrays, {field} is type {}",
                            crate::order::type_name(stages)
                        ),
                    ));
                };
                let mut documents = Vec::with_capacity(stages.len());
                for stage in stages {
                    let Bson::Document(stage) = stage else {
                        return Err(Error::location(40171, "subpipeline of $facet must be an array of objects"));
                    };
                    if stage.keys().next().is_some_and(|key| {
                        matches!(key.as_str(), "$facet" | "$out" | "$merge" | "$collStats" | "$indexStats" | "$geoNear")
                    }) {
                        return Err(Error::location(
                            40600,
                            format!(
                                "{} is not allowed to be used within a $facet stage",
                                stage.keys().next().cloned().unwrap_or_default()
                            ),
                        ));
                    }
                    documents.push(stage.clone());
                }
                parsed.push((field.clone(), Pipeline::parse(&documents)?));
            }
            Stage::Facet(parsed)
        }
        "$unwind" => {
            let (path, include_index, preserve) = match argument {
                Bson::String(path) => (path.clone(), None, false),
                Bson::Document(spec) => {
                    let Some(Bson::String(path)) = spec.get("path") else {
                        return Err(Error::location(28812, "no path specified to $unwind stage"));
                    };
                    let include_index = match spec.get("includeArrayIndex") {
                        None => None,
                        Some(Bson::String(index)) if !index.is_empty() && !index.starts_with('$') => {
                            Some(index.clone())
                        }
                        Some(_) => {
                            return Err(Error::location(
                                28810,
                                "includeArrayIndex option to $unwind stage should not be prefixed with a '$'",
                            ));
                        }
                    };
                    let preserve = match spec.get("preserveNullAndEmptyArrays") {
                        None => false,
                        Some(Bson::Boolean(preserve)) => *preserve,
                        Some(_) => {
                            return Err(Error::location(
                                28809,
                                "expected a boolean for the preserveNullAndEmptyArrays option to $unwind stage",
                            ));
                        }
                    };
                    for key in spec.keys() {
                        if !matches!(key.as_str(), "path" | "includeArrayIndex" | "preserveNullAndEmptyArrays") {
                            return Err(Error::location(28811, format!("unrecognized option to $unwind stage: {key}")));
                        }
                    }
                    (path.clone(), include_index, preserve)
                }
                _ => {
                    return Err(Error::location(
                        15981,
                        "expected either a string or an object as specification for $unwind stage",
                    ));
                }
            };
            let Some(path) = path.strip_prefix('$') else {
                return Err(Error::location(
                    28818,
                    format!("path option to $unwind stage should be prefixed with a '$': {path}"),
                ));
            };
            Stage::Unwind { parts: path.split('.').map(str::to_owned).collect(), include_index, preserve }
        }
        "$lookup" => Stage::Lookup(Box::new(parse_lookup(argument)?)),
        "$unionWith" => {
            let (collection, stages) = match argument {
                Bson::String(collection) => (collection.clone(), Vec::new()),
                Bson::Document(spec) => {
                    let Some(Bson::String(collection)) = spec.get("coll") else {
                        return Err(Error::unsupported("stage", "$unionWith without a collection"));
                    };
                    let stages = match spec.get("pipeline") {
                        None => Vec::new(),
                        Some(Bson::Array(stages)) => stages.iter().filter_map(Bson::as_document).cloned().collect(),
                        Some(_) => return Err(Error::failed_to_parse("$unionWith 'pipeline' must be an array")),
                    };
                    (collection.clone(), stages)
                }
                _ => {
                    return Err(Error::failed_to_parse(
                        "the $unionWith stage specification must be an object or string",
                    ));
                }
            };
            Stage::UnionWith { collection, pipeline: Pipeline::parse(&stages)? }
        }
        "$replaceRoot" => {
            let Bson::Document(spec) = argument else {
                return Err(Error::location(40228, "expected an object as specification for $replaceRoot stage"));
            };
            let Some(root) = spec.get("newRoot") else {
                return Err(Error::location(40231, "no newRoot specified for the $replaceRoot stage"));
            };
            Stage::ReplaceRoot(expr::parse(root)?)
        }
        "$replaceWith" => Stage::ReplaceRoot(expr::parse(argument)?),
        "$sortByCount" => {
            let key = expr::parse(argument)?;
            let sort = Sort::parse(&bson::doc! { "count": -1 })?;
            return Ok(vec![
                Stage::Group {
                    id: key,
                    fields: vec![("count".to_owned(), AccumulatorKind::Sum, Expression::Constant(Bson::Int32(1)))],
                    later_wins: true,
                },
                Stage::Sort(sort),
            ]);
        }
        "$out" | "$merge" => return Err(Error::unsupported("stage", name.clone())),
        other => {
            const KNOWN: &[&str] = &[
                "$graphLookup",
                "$geoNear",
                "$search",
                "$searchMeta",
                "$vectorSearch",
                "$setWindowFields",
                "$densify",
                "$fill",
                "$documents",
                "$changeStream",
                "$collStats",
                "$indexStats",
                "$currentOp",
                "$listSessions",
                "$planCacheStats",
                "$sample",
                "$bucket",
                "$bucketAuto",
                "$redact",
                "$listLocalSessions",
                "$listSearchIndexes",
                "$shardedDataDistribution",
                "$changeStreamSplitLargeEvent",
                "$listSampledQueries",
                "$queryStats",
            ];
            if KNOWN.contains(&other) || other.starts_with("$_internal") {
                return Err(unsupported_stage(other));
            }
            return Err(Error::location(40324, format!("Unrecognized pipeline stage name: '{other}'")));
        }
    }])
}

fn whole_number(value: &Bson) -> Option<i64> {
    Number::of(value).filter(|number| number.is_integral()).and_then(Number::truncated_long)
}

fn parse_lookup(argument: &Bson) -> Result<Lookup> {
    let Bson::Document(spec) = argument else {
        return Err(Error::location(40319, "the $lookup specification must be an Object"));
    };
    let from = match spec.get("from") {
        Some(Bson::String(from)) => from.clone(),
        Some(_) => return Err(Error::unsupported("stage", "$lookup from another database")),
        None => return Err(Error::location(40321, "must specify 'from' field for a $lookup")),
    };
    let output = match spec.get("as") {
        Some(Bson::String(output)) => output.clone(),
        _ => return Err(Error::location(40321, "must specify 'as' field for a $lookup")),
    };
    let text = |key: &str| -> Result<Option<String>> {
        match spec.get(key) {
            None => Ok(None),
            Some(Bson::String(value)) => Ok(Some(value.clone())),
            Some(_) => Err(Error::failed_to_parse(format!("$lookup argument '{key}: …' must be a string"))),
        }
    };
    let local = text("localField")?.map(|local| local.split('.').map(str::to_owned).collect());
    let foreign = text("foreignField")?;
    if local.is_some() != foreign.is_some() {
        return Err(Error::failed_to_parse(
            "$lookup requires both or neither of 'localField' and 'foreignField' to be specified",
        ));
    }
    let mut lets = Vec::new();
    if let Some(Bson::Document(variables)) = spec.get("let") {
        for (name, value) in variables {
            lets.push((name.clone(), expr::parse(value)?));
        }
    }
    let stages: Vec<Document> = match spec.get("pipeline") {
        None => Vec::new(),
        Some(Bson::Array(stages)) => stages.iter().filter_map(Bson::as_document).cloned().collect(),
        Some(_) => return Err(Error::failed_to_parse("$lookup 'pipeline' must be an array")),
    };
    if local.is_none() && spec.get("pipeline").is_none() {
        return Err(Error::failed_to_parse(
            "$lookup requires either 'pipeline' or both 'localField' and 'foreignField' to be specified",
        ));
    }
    for key in spec.keys() {
        if !matches!(key.as_str(), "from" | "as" | "localField" | "foreignField" | "let" | "pipeline") {
            return Err(Error::failed_to_parse(format!("unknown argument to $lookup: {key}")));
        }
    }
    Ok(Lookup { from, local, foreign, output, lets, pipeline: Pipeline::parse(&stages)?, classic: false })
}

#[allow(clippy::too_many_lines)]
fn run_stage(
    stage: &Stage,
    documents: Vec<Document>,
    source: &dyn Source,
    variables: &Variables,
) -> Result<Vec<Document>> {
    Ok(match stage {
        Stage::Match(filter, _) => {
            let mut kept = Vec::with_capacity(documents.len());
            for document in documents {
                if filter.matches_with(&document, variables)? {
                    kept.push(document);
                }
            }
            kept
        }
        Stage::Project(projection) | Stage::Unset(projection) => {
            documents.iter().map(|document| projection.apply(document, variables)).collect::<Result<_>>()?
        }
        Stage::AddFields(add) => {
            documents.iter().map(|document| add.apply(document, variables)).collect::<Result<_>>()?
        }
        Stage::Group { id, fields, later_wins } => {
            let mut groups: Vec<(Bson, Vec<Accumulator>)> = Vec::new();
            for document in &documents {
                let root = Bson::Document(document.clone());
                let key = id.evaluate(&root, variables)?.unwrap_or(Bson::Null);
                let at =
                    match groups.iter().position(|(existing, _)| equal(existing, &key)) {
                        Some(at) => at,
                        None => {
                            groups.push((
                                key,
                                fields
                                    .iter()
                                    .map(|(_, kind, _)| {
                                        if *later_wins {
                                            Accumulator::for_group(*kind)
                                        } else {
                                            Accumulator::new(*kind)
                                        }
                                    })
                                    .collect(),
                            ));
                            groups.len() - 1
                        }
                    };
                for ((_, _, expression), accumulator) in fields.iter().zip(groups[at].1.iter_mut()) {
                    accumulator.add(expression.evaluate(&root, variables)?)?;
                }
            }
            let mut out = Vec::with_capacity(groups.len());
            for (key, accumulators) in groups {
                let mut document = Document::new();
                document.insert("_id", key);
                for ((field, _, _), accumulator) in fields.iter().zip(accumulators) {
                    if let Some(value) = accumulator.result()? {
                        document.insert(field.clone(), value);
                    }
                }
                out.push(document);
            }
            out
        }
        Stage::Sort(sort) => {
            let mut documents = documents;
            sort.sort(&mut documents)?;
            documents
        }
        Stage::Limit(limit) => documents.into_iter().take(*limit).collect(),
        Stage::Skip(skip) => documents.into_iter().skip(*skip).collect(),
        Stage::Count(field) => {
            if documents.is_empty() {
                Vec::new()
            } else {
                let count = number::int_or_long(i64::try_from(documents.len()).unwrap_or(i64::MAX)).to_bson();
                let mut document = Document::new();
                document.insert(field.clone(), count);
                vec![document]
            }
        }
        Stage::Facet(facets) => {
            let mut document = Document::new();
            for (field, pipeline) in facets {
                let results = pipeline.run(documents.clone(), source, variables)?;
                document.insert(field.clone(), Bson::Array(results.into_iter().map(Bson::Document).collect()));
            }
            vec![document]
        }
        Stage::Unwind { parts, include_index, preserve } => {
            let mut out = Vec::with_capacity(documents.len());
            for document in documents {
                unwind(document, parts, include_index.as_deref(), *preserve, &mut out);
            }
            out
        }
        Stage::Lookup(lookup) => {
            let mut out = Vec::with_capacity(documents.len());
            for mut document in documents {
                let root = Bson::Document(document.clone());
                let mut inner = variables.clone();
                for (name, expression) in &lookup.lets {
                    inner = inner.with(name, expression.evaluate(&root, variables)?);
                }
                let filter = match (&lookup.local, &lookup.foreign) {
                    (Some(local), Some(foreign)) => lookup_filter(&document, local, foreign, lookup.classic)?,
                    _ => Document::new(),
                };
                let foreign = source.find(&lookup.from, &filter)?;
                let joined = lookup.pipeline.run(foreign, source, &inner)?;
                set_dotted(
                    &mut document,
                    &lookup.output,
                    Bson::Array(joined.into_iter().map(Bson::Document).collect()),
                );
                out.push(document);
            }
            out
        }
        Stage::UnionWith { collection, pipeline } => {
            let mut documents = documents;
            let others = source.find(collection, &Document::new())?;
            documents.extend(pipeline.run(others, source, variables)?);
            documents
        }
        Stage::ReplaceRoot(expression) => {
            let mut out = Vec::with_capacity(documents.len());
            for document in documents {
                let root = Bson::Document(document);
                match expression.evaluate(&root, variables)? {
                    Some(Bson::Document(new_root)) => out.push(new_root),
                    other => {
                        let shown = other.as_ref().map_or_else(|| "MISSING".to_owned(), ToString::to_string);
                        let kind = other.as_ref().map_or("missing", crate::order::type_name);
                        return Err(Error::location(
                            40228,
                            format!(
                                "'replacement document' must evaluate to an object, but resulting value was: {shown}. Type of resulting value: '{kind}'. Input document: {root}"
                            ),
                        ));
                    }
                }
            }
            out
        }
    })
}

/// The filter of the documents a `$lookup` joins to a document : the values of its local field (a list by its
/// elements), each matched by equality (a regular expression too, as a value) ; a missing field matches `null`.
fn lookup_filter(document: &Document, local: &[String], foreign: &str, classic: bool) -> Result<Document> {
    let parts: Vec<&str> = local.iter().map(String::as_str).collect();
    let mut reached = Vec::new();
    crate::path::walk(document, &parts, crate::path::Leaf::Expand, &mut reached);
    // One value is matched with `$eq`, several (a list on the way) with `$in`.
    let several = reached.len() > 1;
    let mut values: Vec<Bson> = Vec::new();
    let mut patterns: Vec<Bson> = Vec::new();
    let mut undefined = false;
    for value in reached {
        match value {
            // A document of a list without the field gives nothing ; a field missing altogether is `null` (below).
            None => {}
            // A list is matched by its elements (given by the walk) ; the list itself is left out.
            Some(Bson::Array(_)) => {}
            Some(Bson::Undefined) => {
                if classic {
                    return Err(Error::bad_value(if several {
                        "Cannot insert undefined into InListData"
                    } else {
                        "cannot compare to undefined"
                    }));
                }
                undefined = true;
            }
            Some(pattern @ Bson::RegularExpression(_)) => patterns.push(pattern.clone()),
            Some(value) => {
                if !values.iter().any(|known| equal(known, value)) {
                    values.push(value.clone());
                }
            }
        }
    }
    if values.is_empty() && patterns.is_empty() && !undefined {
        values.push(Bson::Null);
    }
    let mut clauses: Vec<Bson> = Vec::new();
    if !values.is_empty() {
        clauses.push(Bson::Document(bson::doc! { foreign: { "$in": values } }));
    }
    for pattern in patterns {
        clauses.push(Bson::Document(bson::doc! { foreign: { "$eq": pattern } }));
    }
    if undefined {
        clauses.push(Bson::Document(bson::doc! { foreign: { "$type": 6 } }));
    }
    Ok(if clauses.len() == 1 {
        match clauses.remove(0) {
            Bson::Document(single) => single,
            _ => Document::new(),
        }
    } else {
        bson::doc! { "$or": clauses }
    })
}

/// Sets a value at a dotted path of a document, making the documents on the way.
fn set_dotted(document: &mut Document, path: &str, value: Bson) {
    match path.split_once('.') {
        None => {
            document.insert(path.to_owned(), value);
        }
        Some((first, rest)) => {
            let mut inner = match document.get(first) {
                Some(Bson::Document(inner)) => inner.clone(),
                _ => Document::new(),
            };
            set_dotted(&mut inner, rest, value);
            document.insert(first.to_owned(), Bson::Document(inner));
        }
    }
}

/// `$unwind` of one document.
fn unwind(document: Document, parts: &[String], include_index: Option<&str>, preserve: bool, out: &mut Vec<Document>) {
    let value = get_in_documents(&document, parts);
    let with_index = |mut document: Document, index: Option<i64>| -> Document {
        if let Some(field) = include_index {
            set_dotted(&mut document, field, index.map_or(Bson::Null, Bson::Int64));
        }
        document
    };
    match value {
        Some(Bson::Array(items)) => {
            if items.is_empty() {
                if preserve {
                    let mut kept = document;
                    remove_in_documents(&mut kept, parts);
                    out.push(with_index(kept, None));
                }
                return;
            }
            for (index, item) in items.into_iter().enumerate() {
                let mut unwound = document.clone();
                replace_in_documents(&mut unwound, parts, item);
                out.push(with_index(unwound, Some(i64::try_from(index).unwrap_or(i64::MAX))));
            }
        }
        None | Some(Bson::Null | Bson::Undefined) => {
            if preserve {
                out.push(with_index(document, None));
            }
        }
        Some(_) => out.push(with_index(document, None)),
    }
}

/// The value at a dotted path through documents only.
fn get_in_documents(document: &Document, parts: &[String]) -> Option<Bson> {
    let (first, rest) = parts.split_first()?;
    let value = document.get(first)?;
    if rest.is_empty() {
        return Some(value.clone());
    }
    match value {
        Bson::Document(inner) => get_in_documents(inner, rest),
        _ => None,
    }
}

fn replace_in_documents(document: &mut Document, parts: &[String], value: Bson) {
    let Some((first, rest)) = parts.split_first() else { return };
    if rest.is_empty() {
        document.insert(first.clone(), value);
        return;
    }
    if let Some(Bson::Document(inner)) = document.get_mut(first) {
        replace_in_documents(inner, rest, value);
    }
}

fn remove_in_documents(document: &mut Document, parts: &[String]) {
    let Some((first, rest)) = parts.split_first() else { return };
    if rest.is_empty() {
        document.remove(first);
        return;
    }
    if let Some(Bson::Document(inner)) = document.get_mut(first) {
        remove_in_documents(inner, rest);
    }
}

// ───────────────────────────────────────────── accumulators ─────────────────────────────────────────────

/// An accumulator of `$group` (and of the expressions `$sum`, `$avg`, `$min`, `$max` over a list).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(missing_docs)]
pub enum AccumulatorKind {
    Sum,
    Avg,
    Min,
    Max,
    First,
    Last,
    Push,
    AddToSet,
    MergeObjects,
    StdDevPop,
    StdDevSamp,
}

/// What an accumulator has gathered.
#[derive(Debug, Clone)]
pub struct Accumulator {
    kind: AccumulatorKind,
    sum: number::Sum,
    count: u64,
    /// The values of the standard deviation (Welford : count, mean, sum of squares).
    mean: f64,
    squares: f64,
    best: Option<Bson>,
    /// Of two equal values, `$min` and `$max` keep the later one : `$group` (run by MongoDB's engine of slot-based
    /// plans). The expressions `$min` and `$max` keep the first one.
    later_wins: bool,
    first: Option<Option<Bson>>,
    last: Option<Bson>,
    list: Vec<Bson>,
    merged: Document,
}

impl Accumulator {
    /// A new accumulator of an expression (`$sum`, `$avg`, `$min`, `$max` over a list).
    #[must_use]
    pub fn new(kind: AccumulatorKind) -> Self {
        Self {
            kind,
            sum: number::Sum::new(true),
            count: 0,
            mean: 0.0,
            squares: 0.0,
            best: None,
            later_wins: false,
            first: None,
            last: None,
            list: Vec::new(),
            merged: Document::new(),
        }
    }

    /// A new accumulator of `$group`.
    #[must_use]
    pub fn for_group(kind: AccumulatorKind) -> Self {
        Self { later_wins: true, ..Self::new(kind) }
    }

    /// Takes one value (`None` : missing).
    ///
    /// # Errors
    ///
    /// `$mergeObjects` of a value which is no document.
    pub fn add(&mut self, value: Option<Bson>) -> Result<()> {
        match self.kind {
            AccumulatorKind::Sum | AccumulatorKind::Avg => {
                if let Some(number) = value.as_ref().and_then(Number::of) {
                    self.sum.add(number);
                    self.count += 1;
                }
            }
            AccumulatorKind::Min | AccumulatorKind::Max => {
                let Some(value) = value.filter(|value| !matches!(value, Bson::Null | Bson::Undefined)) else {
                    return Ok(());
                };
                let better = match &self.best {
                    None => true,
                    Some(best) => {
                        let order = compare(&value, best);
                        let wanted = if self.kind == AccumulatorKind::Min { Ordering::Less } else { Ordering::Greater };
                        order == wanted || (self.later_wins && order == Ordering::Equal)
                    }
                };
                if better {
                    self.best = Some(value);
                }
            }
            AccumulatorKind::First => {
                if self.first.is_none() {
                    self.first = Some(value);
                }
            }
            AccumulatorKind::Last => self.last = Some(value.unwrap_or(Bson::Null)),
            AccumulatorKind::Push => {
                if let Some(value) = value {
                    self.list.push(value);
                }
            }
            AccumulatorKind::AddToSet => {
                if let Some(value) = value
                    && !self.list.iter().any(|known| equal(known, &value))
                {
                    self.list.push(value);
                }
            }
            AccumulatorKind::MergeObjects => match value {
                Some(Bson::Document(document)) => {
                    for (name, value) in document {
                        self.merged.insert(name, value);
                    }
                }
                None | Some(Bson::Null | Bson::Undefined) => {}
                Some(other) => {
                    return Err(Error::location(
                        40400,
                        format!(
                            "$mergeObjects requires object inputs, but input {other} is of type {}",
                            crate::order::type_name(&other)
                        ),
                    ));
                }
            },
            AccumulatorKind::StdDevPop | AccumulatorKind::StdDevSamp => {
                if let Some(number) = value.as_ref().and_then(Number::of) {
                    let value = number.to_f64();
                    self.count += 1;
                    #[allow(clippy::cast_precision_loss)]
                    let count = self.count as f64;
                    let delta = value - self.mean;
                    self.mean += delta / count;
                    self.squares += delta * (value - self.mean);
                }
            }
        }
        Ok(())
    }

    /// What the accumulator gives ; `None` : nothing (the field is left out).
    ///
    /// # Errors
    ///
    /// None today ; kept for accumulators which can fail.
    pub fn result(self) -> Result<Option<Bson>> {
        Ok(match self.kind {
            AccumulatorKind::Sum => Some(self.sum.total().to_bson()),
            AccumulatorKind::Avg => {
                if self.count == 0 {
                    Some(Bson::Null)
                } else if self.sum.has_decimal() {
                    let count = number::Dec::of_i64(i64::try_from(self.count).unwrap_or(i64::MAX));
                    let total = self.sum.decimal_total();
                    Some(Bson::Decimal128(total.divide(count).unwrap_or(count).to_decimal128()))
                } else {
                    #[allow(clippy::cast_precision_loss)]
                    let average = self.sum.double_total() / self.count as f64;
                    Some(Bson::Double(average))
                }
            }
            AccumulatorKind::Min | AccumulatorKind::Max => Some(self.best.unwrap_or(Bson::Null)),
            AccumulatorKind::First => Some(self.first.flatten().unwrap_or(Bson::Null)),
            AccumulatorKind::Last => Some(self.last.unwrap_or(Bson::Null)),
            AccumulatorKind::Push | AccumulatorKind::AddToSet => Some(Bson::Array(self.list)),
            AccumulatorKind::MergeObjects => Some(Bson::Document(self.merged)),
            AccumulatorKind::StdDevPop => {
                if self.count == 0 {
                    Some(Bson::Null)
                } else {
                    #[allow(clippy::cast_precision_loss)]
                    let variance = self.squares / self.count as f64;
                    Some(Bson::Double(variance.sqrt()))
                }
            }
            AccumulatorKind::StdDevSamp => {
                if self.count < 2 {
                    Some(Bson::Null)
                } else {
                    #[allow(clippy::cast_precision_loss)]
                    let variance = self.squares / (self.count - 1) as f64;
                    Some(Bson::Double(variance.sqrt()))
                }
            }
        })
    }
}

#[cfg(test)]
#[allow(clippy::needless_pass_by_value, clippy::redundant_clone)]
mod tests {
    use bson::{bson, doc};

    use super::*;

    struct Collections(Vec<(String, Vec<Document>)>);

    impl Source for Collections {
        fn find(&self, collection: &str, filter: &Document) -> Result<Vec<Document>> {
            let filter = Filter::parse(filter)?;
            let mut found = Vec::new();
            for (name, documents) in &self.0 {
                if name == collection {
                    for document in documents {
                        if filter.matches(document)? {
                            found.push(document.clone());
                        }
                    }
                }
            }
            Ok(found)
        }
    }

    fn run(stages: Vec<Document>, input: Vec<Document>) -> Vec<Document> {
        Pipeline::parse(&stages).expect("a pipeline").run(input, &NoSource, &Variables::default()).expect("run")
    }

    fn sales() -> Vec<Document> {
        vec![
            doc! { "_id": 1, "item": "a", "qty": 2, "price": 10 },
            doc! { "_id": 2, "item": "b", "qty": 1, "price": 20.5 },
            doc! { "_id": 3, "item": "a", "qty": 5, "price": 10 },
            doc! { "_id": 4, "item": null, "qty": 1 },
            doc! { "_id": 5, "qty": 3 },
        ]
    }

    #[test]
    fn group_and_its_accumulators() {
        let out = run(
            vec![
                doc! { "$group": {
                    "_id": "$item",
                    "total": { "$sum": "$qty" },
                    "count": { "$sum": 1 },
                    "average": { "$avg": "$price" },
                    "lowest": { "$min": "$price" },
                    "highest": { "$max": "$price" },
                    "first": { "$first": "$_id" },
                    "last": { "$last": "$price" },
                    "ids": { "$push": "$_id" },
                    "prices": { "$addToSet": "$price" },
                    "n": { "$count": {} },
                } },
                doc! { "$sort": { "_id": 1 } },
            ],
            sales(),
        );
        assert_eq!(
            out,
            vec![
                doc! { "_id": null, "total": 4, "count": 2, "average": null, "lowest": null, "highest": null, "first": 4, "last": null, "ids": [4, 5], "prices": [], "n": 2 },
                doc! { "_id": "a", "total": 7, "count": 2, "average": 10.0, "lowest": 10, "highest": 10, "first": 1, "last": 10, "ids": [1, 3], "prices": [10], "n": 2 },
                doc! { "_id": "b", "total": 1, "count": 1, "average": 20.5, "lowest": 20.5, "highest": 20.5, "first": 2, "last": 20.5, "ids": [2], "prices": [20.5], "n": 1 },
            ]
        );
    }

    #[test]
    fn match_sort_limit_skip_count_and_project() {
        let out = run(
            vec![
                doc! { "$match": { "qty": { "$gte": 2 } } },
                doc! { "$sort": { "qty": -1 } },
                doc! { "$skip": 1 },
                doc! { "$limit": 1 },
                doc! { "$project": { "qty": 1, "_id": 0 } },
            ],
            sales(),
        );
        assert_eq!(out, vec![doc! { "qty": 3 }]);
        assert_eq!(
            run(vec![doc! { "$match": { "item": "a" } }, doc! { "$count": "n" }], sales()),
            vec![doc! { "n": 2 }]
        );
        assert!(run(vec![doc! { "$match": { "item": "z" } }, doc! { "$count": "n" }], sales()).is_empty());
    }

    #[test]
    fn facet_unwind_and_sort_by_count() {
        let out = run(
            vec![doc! { "$facet": { "count": [{ "$count": "n" }], "items": [{ "$sortByCount": "$item" }] } }],
            sales(),
        );
        assert_eq!(
            out,
            vec![
                doc! { "count": [{ "n": 5 }], "items": [{ "_id": "a", "count": 2 }, { "_id": null, "count": 2 }, { "_id": "b", "count": 1 }] }
            ]
        );
        let unwound = run(
            vec![doc! { "$unwind": { "path": "$l", "includeArrayIndex": "i", "preserveNullAndEmptyArrays": true } }],
            vec![
                doc! { "_id": 1, "l": [7, 8] },
                doc! { "_id": 2, "l": [] },
                doc! { "_id": 3 },
                doc! { "_id": 4, "l": 9 },
            ],
        );
        assert_eq!(
            unwound,
            vec![
                doc! { "_id": 1, "l": 7, "i": 0_i64 },
                doc! { "_id": 1, "l": 8, "i": 1_i64 },
                doc! { "_id": 2, "i": null },
                doc! { "_id": 3, "i": null },
                doc! { "_id": 4, "l": 9, "i": null },
            ]
        );
    }

    #[test]
    fn lookup_and_union_with() {
        let source = Collections(vec![
            ("users".to_owned(), vec![doc! { "_id": 10, "name": "ann" }, doc! { "_id": 11, "name": "bob" }]),
            (
                "orders".to_owned(),
                vec![doc! { "_id": 1, "user": 10 }, doc! { "_id": 2, "user": [10, 11] }, doc! { "_id": 3 }],
            ),
        ]);
        let pipeline = Pipeline::parse(&[
            doc! { "$lookup": { "from": "users", "localField": "user", "foreignField": "_id", "as": "people" } },
            doc! { "$project": { "names": "$people.name" } },
        ])
        .expect("a pipeline");
        let orders = source.find("orders", &doc! {}).expect("orders");
        let out = pipeline.run(orders, &source, &Variables::default()).expect("run");
        assert_eq!(
            out,
            vec![
                doc! { "_id": 1, "names": ["ann"] },
                doc! { "_id": 2, "names": ["ann", "bob"] },
                doc! { "_id": 3, "names": [] }
            ]
        );

        let with_let = Pipeline::parse(&[doc! { "$lookup": {
            "from": "users", "let": { "who": "$user" },
            "pipeline": [{ "$match": { "$expr": { "$eq": ["$_id", "$$who"] } } }, { "$project": { "_id": 0, "name": 1 } }],
            "as": "people",
        } }])
        .expect("a pipeline");
        let out = with_let.run(vec![doc! { "_id": 1, "user": 11 }], &source, &Variables::default()).expect("run");
        assert_eq!(out, vec![doc! { "_id": 1, "user": 11, "people": [{ "name": "bob" }] }]);

        let union = Pipeline::parse(&[
            doc! { "$unionWith": { "coll": "users", "pipeline": [{ "$match": { "name": "bob" } }] } },
        ])
        .expect("a pipeline");
        let out = union.run(vec![doc! { "_id": 0 }], &source, &Variables::default()).expect("run");
        assert_eq!(out, vec![doc! { "_id": 0 }, doc! { "_id": 11, "name": "bob" }]);
    }

    #[test]
    fn replace_root_add_fields_and_unset() {
        let out = run(
            vec![
                doc! { "$replaceRoot": { "newRoot": { "$mergeObjects": [{ "x": 0 }, "$inner"] } } },
                doc! { "$set": { "y": { "$add": ["$x", 1] } } },
                doc! { "$unset": "x" },
            ],
            vec![doc! { "_id": 1, "inner": { "x": 5 } }],
        );
        assert_eq!(out, vec![doc! { "y": 6 }]);
        let error = Pipeline::parse(&[doc! { "$replaceWith": "$missing" }]).expect("a pipeline").run(
            vec![doc! {}],
            &NoSource,
            &Variables::default(),
        );
        assert_eq!(error.map_err(|error| error.code()).err(), Some(Some(40228)));
    }

    #[test]
    fn what_is_refused() {
        let code = |stage: Document| Pipeline::parse(&[stage]).map_err(|error| error.code()).err().flatten();
        assert_eq!(code(doc! { "$limit": 0 }), Some(15958));
        assert_eq!(code(doc! { "$sort": {} }), Some(15976));
        assert_eq!(code(doc! { "$group": { "total": { "$sum": 1 } } }), Some(15955));
        assert_eq!(code(doc! { "$group": { "_id": null, "x": { "$nothing": 1 } } }), Some(15952));
        assert_eq!(code(doc! { "$nothing": 1 }), Some(40324));
        assert_eq!(code(doc! { "$match": {}, "$limit": 1 }), Some(40323));
        let error = Pipeline::parse(&[doc! { "$graphLookup": {} }]).expect_err("not run");
        assert_eq!(error.to_string(), "This stage needs MongoDB as the store of API Maker : $graphLookup.");
        assert!(matches!(Pipeline::parse(&[doc! { "$out": "x" }]), Err(Error::Unsupported { .. })));
    }

    #[test]
    fn the_sum_of_a_group_widens() {
        let out = run(
            vec![doc! { "$group": { "_id": null, "s": { "$sum": "$n" } } }],
            vec![doc! { "n": i32::MAX }, doc! { "n": 1 }],
        );
        assert_eq!(out, vec![doc! { "_id": null, "s": 2_147_483_648_i64 }]);
        let out = run(
            vec![doc! { "$group": { "_id": null, "s": { "$sum": "$n" } } }],
            vec![doc! { "n": i64::MAX }, doc! { "n": 1 }],
        );
        assert_eq!(out, vec![doc! { "_id": null, "s": 9_223_372_036_854_775_808.0 }]);
        let _ = bson!(1);
    }
}
