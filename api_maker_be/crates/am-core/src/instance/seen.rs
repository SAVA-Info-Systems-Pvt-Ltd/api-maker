//! What a pipeline of an aggregation sees of the tables it reads.
//!
//! MongoDB runs a pipeline by itself. A stage which reads another collection (`$lookup`, `$graphLookup`, `$unionWith`) gets
//! every row of it with every column, and no API of that table is called which could keep something back. So what the APIs of a
//! table would not give is left out in the pipeline, before it runs : the rows which are not the person's, the columns the
//! groups of the caller do not let it read ([`View`]). The rows of the table the pipeline runs on are cut at its start
//! ([`keep`]), the ones of the others in the stages which read them ([`keep_joins`]), at any depth : a stage can have pipelines
//! of its own.
//!
//! The columns are named which may be seen, not the ones which may not : a document can have fields its schema does not know.

use std::collections::{BTreeMap, BTreeSet};

use bson::{Bson, Document, doc};

use super::asked::{Named as Asked, choosing, not_readable, refused};
use super::pipeline::{First, Named, searches_text};
use super::{columns, schema};
use crate::error::Outcome;

/// What somebody sees of a table.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct View {
    /// The condition its rows meet. `None` : every row.
    pub(crate) rows: Option<Document>,
    /// Its columns. `None` : every column.
    pub(crate) columns: Option<Columns>,
}

/// The columns of a table somebody sees.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Columns {
    /// Their paths : each stands for everything below it.
    seen: Vec<String>,
    /// The ones which are known and not seen. A question on one of them is refused : answered with nothing it would look as if
    /// the rows had none.
    hidden: Vec<String>,
    /// The hidden ones whose name is no news to the caller : it may write them.
    told: Vec<String>,
}

/// The tables a pipeline reads besides its own, with what is seen of each.
pub(crate) type Views = BTreeMap<Named, View>;

fn is_below(of: &str, path: &str) -> bool {
    path.strip_prefix(of).is_some_and(|rest| rest.starts_with('.'))
}

impl Columns {
    /// The columns with these paths, and nothing else.
    pub(crate) fn only(seen: &[String]) -> Self {
        Self { seen: outermost(seen.iter().cloned()), ..Self::default() }
    }

    /// The columns the groups of a caller let it read of a table (`rules` : what each group which lists columns of the table says).
    /// `None` when no group says anything : every column is there then.
    pub(crate) fn of(rules: &[&Document], of_table: Option<&Document>) -> Option<Self> {
        if rules.is_empty() {
            return None;
        }
        let known: BTreeSet<String> = of_table.map(schema::column_paths).unwrap_or_default().into_iter().collect();
        let listed: BTreeSet<&String> = rules.iter().flat_map(|rules| rules.keys()).collect();
        let may_read = |path: &str| rules.iter().all(|rules| columns::may_read(rules, path));
        // A column with parts is seen by the parts a group lists, not as a whole.
        let has_parts = |path: &str| {
            let is_part = |other: &&String| is_below(path, other);
            listed.iter().any(is_part) || known.iter().any(|other| is_part(&other))
        };
        let seen = listed.iter().filter(|path| may_read(path) && !has_parts(path)).map(|path| (*path).clone());
        let seen = outermost(seen);
        let all = known.iter().chain(listed.iter().copied());
        let hidden: BTreeSet<String> = all.filter(|path| !may_read(path)).cloned().collect();
        let told = hidden.iter().filter(|path| rules.iter().any(|rules| columns::may_write(rules, path))).cloned();
        Some(Self { seen, told: told.collect(), hidden: hidden.into_iter().collect() })
    }

    /// Whether a column may be asked before anything is left out of the rows : one which is seen, or a part of one.
    pub(crate) fn may_be_asked(&self, path: &str) -> bool {
        self.seen.iter().any(|seen| seen == path || is_below(seen, path))
    }

    /// Refuses a question on a column which is known and not seen, or on one with such a part.
    fn check(&self, path: &str) -> Outcome<()> {
        let hides = |hidden: &&String| *hidden == path || is_below(hidden, path) || is_below(path, hidden);
        if self.may_be_asked(path) || !self.hidden.iter().any(|hidden| hides(&hidden)) {
            return Ok(());
        }
        // (A column with parts, some of which are seen, is asked without the others.)
        if self.seen.iter().any(|seen| is_below(path, seen)) {
            return Ok(());
        }
        Err(refused(self.told.iter().any(|told| told == path).then_some(path)))
    }

    /// The stage which leaves everything out but the columns which are seen, and `more` : the ones a stage before it made.
    fn stage(&self, more: &[String]) -> Document {
        let names = |path: &&String| path.split('.').all(|step| !step.is_empty() && !step.starts_with('$'));
        let paths = outermost(self.seen.iter().chain(more).filter(names).cloned());
        let mut project: Document = paths.into_iter().map(|path| (path, Bson::Int32(1))).collect();
        if !project.contains_key("_id") {
            project.insert("_id", 0);
        }
        if project.len() == 1 && project.get("_id") == Some(&Bson::Int32(0)) {
            // Nothing is seen : a projection names a column at least.
            project.insert("am_no_column", 1);
        }
        doc! { "$project": project }
    }

    /// The columns which are seen of the items of a list (`as` of `$graphLookup`), in place of the list : a projection which names
    /// what stays would take the other columns of the row away.
    fn of_items(&self, list: &str, more: Option<&str>) -> Document {
        let mut tree = Tree::default();
        for path in self.seen.iter().map(String::as_str).chain(more) {
            if path.split('.').all(|step| !step.is_empty() && !step.starts_with('$')) {
                tree.add(&mut path.split('.'));
            }
        }
        let items = doc! { "$map": { "input": format!("${list}"), "as": "row", "in": tree.object("row", 0) } };
        doc! { "$set": { list: items } }
    }
}

/// Paths as a tree : `address.city` is `city` below `address`.
#[derive(Debug, Default)]
struct Tree(BTreeMap<String, Tree>);

impl Tree {
    fn add<'p>(&mut self, steps: &mut impl Iterator<Item = &'p str>) {
        if let Some(step) = steps.next() {
            self.0.entry(step.to_owned()).or_default().add(steps);
        }
    }

    /// An object of the columns of the tree alone, of the object a variable holds. A column which is not there is not in it.
    fn object(&self, variable: &str, depth: usize) -> Document {
        let part = |(name, below): (&String, &Self)| {
            let value = format!("$${variable}.{name}");
            if below.0.is_empty() {
                return (name.clone(), Bson::String(value));
            }
            // What is below can be an object, or the objects of a list.
            let inner = format!("part{depth}");
            let is_object = doc! { "$eq": [{ "$type": format!("$${inner}") }, "object"] };
            let object = doc! { "$cond": [is_object, below.object(&inner, depth + 1), "$$REMOVE"] };
            let of_list = doc! { "$map": { "input": &value, "as": &inner, "in": object.clone() } };
            let of_one = doc! { "$let": { "vars": { inner: &value }, "in": object } };
            (name.clone(), Bson::from(doc! { "$cond": [{ "$isArray": [&value] }, of_list, of_one] }))
        };
        self.0.iter().map(part).collect()
    }
}

/// Each path once, and none which is below another one.
fn outermost(paths: impl Iterator<Item = String>) -> Vec<String> {
    let all: BTreeSet<String> = paths.collect();
    all.iter().filter(|path| !all.iter().any(|other| is_below(other, path))).cloned().collect()
}

impl View {
    /// Whether everything is seen.
    fn is_whole(&self) -> bool {
        self.rows.is_none() && self.columns.is_none()
    }

    /// The stages a pipeline on the table starts with, when nothing else is in it.
    fn stages(&self) -> Vec<Bson> {
        let rows = self.rows.iter().map(|rows| Bson::from(doc! { "$match": rows.clone() }));
        rows.chain(self.columns.iter().map(|columns| Bson::from(columns.stage(&[])))).collect()
    }

    /// Holds a column a stage names of this table, before any row of it is cut.
    fn check(&self, column: Option<&Bson>) -> Outcome<()> {
        let (Some(columns), Some(Bson::String(column))) = (&self.columns, column) else { return Ok(()) };
        columns.check(column)?;
        if columns.may_be_asked(column) { Ok(()) } else { Err(refused(None)) }
    }
}

/// Keeps a pipeline which runs on a table to what is seen of it : the rows are chosen first, and what comes after sees their
/// columns only which are there for the caller.
///
/// The stages at the start which find rows, choose among them and order them stay in front of that ([`choosing`]). It is where they
/// have to be : MongoDB takes some of them in the first place only ([`First`], a search of text) and reads an index for `$sort`
/// nowhere else, and a condition on another table is followed there only ([`super::read::aggregate`]). They see the rows as they
/// are, so one which asks a column which is not seen does not stay.
///
/// `places` : the columns the table has an index of places for. `$geoNear` goes by it, and only has to name it when there are
/// several.
///
/// # Errors
///
/// A stage which asks a column which is not seen, or would tell of the others all the same (403).
pub(crate) fn keep(stages: &mut Vec<Bson>, view: &View, places: &[String]) -> Outcome<()> {
    if view.is_whole() {
        return Ok(());
    }
    let mut documents: Vec<Document> = stages.iter().filter_map(Bson::as_document).cloned().collect();
    let first = documents.first().and_then(|stage| stage.keys().next()).cloned();
    let gives = first.as_deref().and_then(First::of);
    let name = first.unwrap_or_default();
    match gives {
        // It gives no row : a number of MongoDB with the name of a column is not that column.
        Some(First::Known) if view.rows.is_none() => return Ok(()),
        Some(First::Known | First::Counts) if view.rows.is_some() => {
            return Err(not_readable(
                format!("The stage {name} tells of every row of the table, and you see a part of them."),
                "Count the rows you see : { \"$count\": \"rows\" }.",
            ));
        }
        Some(First::Others) => {
            return Err(not_readable(
                format!(
                    "The stage {name} shows what others ask for or write, also of columns your groups do not let you read."
                ),
                "Ask as an API user whose groups let it read every column of the table.",
            ));
        }
        _ => {}
    }
    let searches = documents.first().is_some_and(searches_text);
    let stays_first = gives.is_some() || searches;
    if let Some(columns) = &view.columns {
        may_ask(&documents, columns, stays_first, places)?;
        if gives == Some(First::Counts) {
            return Ok(());
        }
    }
    let mut place = usize::from(stays_first);
    if let Some(rows) = &view.rows {
        let condition = Bson::from(rows.clone());
        // A search of text is the first stage, and takes the condition beside it.
        match documents.first_mut().filter(|_| searches).and_then(|stage| stage.get_mut("$match")) {
            Some(asked) => {
                let both = doc! { "$match": { "$and": [std::mem::take(asked), condition] } };
                stages[0] = Bson::from(both);
            }
            None => {
                stages.insert(place, Bson::from(doc! { "$match": condition }));
                place += 1;
            }
        }
    }
    if let Some(columns) = &view.columns {
        let behind = stages.iter().skip(place).map_while(Bson::as_document);
        place += choosing(behind, |path| columns.may_be_asked(path));
        stages.insert(place, Bson::from(columns.stage(&made_by(documents.first()))));
    }
    Ok(())
}

/// Refuses the stages which ask a column which is not seen. What stands in front of the rest gets the rows whole.
fn may_ask(stages: &[Document], columns: &Columns, stays_first: bool, places: &[String]) -> Outcome<()> {
    let mut asked: Vec<Asked> = Vec::with_capacity(stages.len());
    for stage in stages {
        let mut named = Asked::default();
        named.stage(stage);
        if named.unnamed_place {
            places.iter().for_each(|column| named.add(column));
        }
        asked.push(named);
    }
    if asked.iter().any(|named| named.index_key) {
        return Err(not_readable(
            "{ $meta: \"indexKey\" } shows every column of an index, also the ones your groups do not let you read."
                .to_owned(),
            "Leave it out, or let the group read every column of the table.",
        ));
    }
    asked.iter().flat_map(|named| &named.paths).try_for_each(|path| columns.check(path))?;
    if stays_first && asked.first().is_some_and(|named| !named.keeps_to(|path| columns.may_be_asked(path))) {
        return Err(refused(None));
    }
    Ok(())
}

/// The columns the first stage makes of its own, which stay in the rows : how far a place is (`$geoNear`).
fn made_by(first: Option<&Document>) -> Vec<String> {
    let near = first.and_then(|stage| stage.get_document("$geoNear").ok());
    let names = near.into_iter().flat_map(|near| ["distanceField", "includeLocs"].map(|name| near.get_str(name).ok()));
    names.flatten().map(str::to_owned).collect()
}

/// Keeps the stages which read other tables to what is seen of each (`views`), at any depth.
///
/// # Errors
///
/// A stage which asks a column of the other table which is not seen, or a stage which is not known to read one (403).
pub(crate) fn keep_joins(stages: &mut Vec<Bson>, views: &Views) -> Outcome<()> {
    let whole = View::default();
    let view_of = |named: Option<&Bson>| -> Outcome<&View> {
        match named.and_then(Named::by) {
            Some(named) => views.get(&named).ok_or_else(|| refused(None)),
            // Rows which are written in the pipeline (`$documents`), or what MongoDB refuses.
            None => Ok(&whole),
        }
    };
    let mut at = 0;
    while at < stages.len() {
        let mut behind = None;
        if let Some(Bson::Document(stage)) = stages.get_mut(at) {
            for (name, given) in stage.iter_mut() {
                match (name.as_str(), given) {
                    ("$lookup", Bson::Document(given)) => {
                        let view = view_of(given.get("from"))?;
                        view.check(given.get("foreignField"))?;
                        inside(given, view, views)?;
                    }
                    ("$unionWith", given) => {
                        // (Without a collection its pipeline has the rows written in it.)
                        let view = view_of(
                            Some(&*given)
                                .filter(|given| given.as_document().is_none_or(|given| given.contains_key("coll"))),
                        )?;
                        if let (Bson::String(collection), false) = (&*given, view.is_whole()) {
                            *given = Bson::from(doc! { "coll": collection });
                        }
                        if let Bson::Document(given) = given {
                            inside(given, view, views)?;
                        }
                    }
                    ("$graphLookup", Bson::Document(given)) => {
                        let view = view_of(given.get("from"))?;
                        behind = graph(given, view)?;
                    }
                    ("$facet", Bson::Document(facets)) => {
                        for (_, pipeline) in facets.iter_mut() {
                            if let Bson::Array(pipeline) = pipeline {
                                keep_joins(pipeline, views)?;
                            }
                        }
                    }
                    // A stage nobody here knows which reads another table inside : it is not cut, so it is not run.
                    (_, given) if !views.is_empty() && reads_inside(given) => return Err(refused(None)),
                    _ => {}
                }
            }
        }
        at += 1;
        if let Some(stage) = behind {
            stages.insert(at, Bson::from(stage));
            at += 1;
        }
    }
    Ok(())
}

/// The pipeline a stage runs on another table : on what is seen of it.
fn inside(given: &mut Document, view: &View, views: &Views) -> Outcome<()> {
    match given.get_mut("pipeline") {
        Some(Bson::Array(pipeline)) => {
            // (`$geoNear` without the name of a column : nobody asked for the indexes of this table.)
            keep(pipeline, view, &[])?;
            keep_joins(pipeline, views)
        }
        // (MongoDB refuses anything else.)
        Some(other) if !matches!(other, Bson::Undefined) => Ok(()),
        _ => {
            let stages = view.stages();
            if !stages.is_empty() {
                given.insert("pipeline", stages);
            }
            Ok(())
        }
    }
}

/// `$graphLookup` : the rows it goes through are the ones which are seen, by columns which are. It has no pipeline, so the columns
/// are left out by a stage behind it.
fn graph(given: &mut Document, view: &View) -> Outcome<Option<Document>> {
    for column in ["connectFromField", "connectToField"] {
        view.check(given.get(column))?;
    }
    if let (Some(columns), Some(condition)) = (&view.columns, given.get("restrictSearchWithMatch")) {
        let mut asked = Asked::default();
        asked.condition(condition);
        asked.paths.iter().try_for_each(|path| columns.check(path))?;
        if !asked.keeps_to(|path| columns.may_be_asked(path)) {
            return Err(refused(None));
        }
    }
    if let Some(rows) = &view.rows {
        let condition = match given.remove("restrictSearchWithMatch") {
            Some(Bson::Document(asked)) if !asked.is_empty() => doc! { "$and": [asked, rows.clone()] },
            _ => rows.clone(),
        };
        given.insert("restrictSearchWithMatch", condition);
    }
    let Some(columns) = &view.columns else { return Ok(None) };
    let list = given.get_str("as").unwrap_or_default();
    // (Without a name MongoDB refuses it.)
    Ok((!list.is_empty()).then(|| columns.of_items(list, given.get_str("depthField").ok())))
}

/// Whether a stage which reads another table is anywhere in a value.
fn reads_inside(value: &Bson) -> bool {
    match value {
        Bson::Document(parts) => parts.iter().any(|(name, value)| {
            matches!(name.as_str(), "$lookup" | "$graphLookup" | "$unionWith") || reads_inside(value)
        }),
        Bson::Array(items) => items.iter().any(reads_inside),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use bson::bson;

    use super::*;
    use crate::error::Thrown;

    fn people() -> View {
        let columns = Columns {
            seen: ["_id", "name", "address.city"].map(str::to_owned).to_vec(),
            hidden: ["password", "address.pin", "box"].map(str::to_owned).to_vec(),
            told: Vec::new(),
        };
        View { rows: None, columns: Some(columns) }
    }

    fn of_diya() -> View {
        View { rows: Some(doc! { "owner": 1 }), columns: None }
    }

    /// The stage which is put into a pipeline on the persons.
    fn cut() -> Bson {
        bson!({ "$project": { "_id": 1, "address.city": 1, "name": 1 } })
    }

    fn views() -> Views {
        let named = |name: &str| Named { database: None, collection: name.to_owned() };
        [(named("people"), people()), (named("orders"), of_diya()), (named("cities"), View::default())].into()
    }

    fn kept(stages: Bson) -> Result<Bson, String> {
        let Bson::Array(mut stages) = stages else { panic!("a list") };
        match keep_joins(&mut stages, &views()) {
            Ok(()) => Ok(Bson::Array(stages)),
            Err(Thrown::Errors(errors)) => {
                assert_eq!(errors[0].get_i32("code").ok(), Some(403));
                Err(errors[0].get_str("message").unwrap_or_default().to_owned())
            }
            Err(other) => panic!("{other:?}"),
        }
    }

    #[test]
    fn what_a_group_does_not_list_is_not_seen() {
        let yes = || doc! { "allowRead": true, "allowWrite": true };
        let no = || doc! { "allowRead": false, "allowWrite": false };
        let may_write = || doc! { "allowRead": false, "allowWrite": true };
        let schema = doc! { "properties": {
            "_id": "objectId", "name": "string", "password": "string", "note": "string", "meta": { "__type": "json" },
            "address": { "city": "string", "pin": "number", "area": "string" }, "items": [{ "price": "number", "name": "string" }],
        } };
        let rules = doc! {
            "_id": yes(), "name": yes(), "password": may_write(), "meta": yes(), "address": yes(), "address.city": yes(), "address.pin": no(),
            "items": yes(), "items.name": yes(),
        };
        let columns = Columns::of(&[&rules], Some(&schema)).expect("some columns");
        assert_eq!(columns.seen, ["_id", "address.city", "items.name", "meta", "name"]);
        // `address` has parts nobody may see, and `note`, `address.area` and `items.price` are not listed.
        assert_eq!(columns.hidden, ["address", "address.area", "address.pin", "items.price", "note", "password"]);
        assert_eq!(columns.told, ["password"]);
        assert_eq!(
            columns.stage(&[]),
            doc! { "$project": { "_id": 1, "address.city": 1, "items.name": 1, "meta": 1, "name": 1 } }
        );
        for (path, asked) in [
            ("name", true),
            ("meta.color", true),
            ("address.city", true),
            ("address", false),
            ("note", false),
            ("nowhere", false),
        ] {
            assert_eq!(columns.may_be_asked(path), asked, "{path}");
        }
        // Two groups : a column both let the caller read.
        let other = doc! { "name": yes(), "password": yes(), "address.city": no() };
        let both = Columns::of(&[&rules, &other], Some(&schema)).expect("some columns");
        assert_eq!(both.seen, ["name"]);
        assert_eq!(both.stage(&[]), doc! { "$project": { "name": 1, "_id": 0 } });
        // Nothing at all, and nobody who says anything.
        let nothing = Columns::of(&[&doc! { "password": no() }], Some(&schema)).expect("no column");
        assert_eq!(nothing.stage(&[]), doc! { "$project": { "_id": 0, "am_no_column": 1 } });
        assert_eq!(Columns::of(&[], Some(&schema)), None);
        // A table without a schema : what is listed.
        assert_eq!(
            Columns::of(&[&rules], None).expect("some columns").seen,
            ["_id", "address.city", "items.name", "meta", "name"]
        );
    }

    #[test]
    fn a_stage_which_reads_another_table_sees_what_the_caller_does() {
        for (stage, wanted) in [
            // Without a pipeline it gets one, and one it has starts with what is seen.
            (
                bson!({ "$lookup": { "from": "people", "localField": "a", "foreignField": "_id", "as": "p" } }),
                bson!({ "$lookup": { "from": "people", "localField": "a", "foreignField": "_id", "as": "p", "pipeline": [cut()] } }),
            ),
            (
                bson!({ "$lookup": { "from": "people", "let": { "x": "$a" }, "pipeline": [{ "$match": { "name": "b" } }, { "$group": { "_id": "$name" } }], "as": "p" } }),
                bson!({ "$lookup": { "from": "people", "let": { "x": "$a" }, "pipeline": [{ "$match": { "name": "b" } }, cut(), { "$group": { "_id": "$name" } }], "as": "p" } }),
            ),
            (bson!({ "$unionWith": "people" }), bson!({ "$unionWith": { "coll": "people", "pipeline": [cut()] } })),
            (
                bson!({ "$unionWith": { "coll": "people" } }),
                bson!({ "$unionWith": { "coll": "people", "pipeline": [cut()] } }),
            ),
            // The rows of a person.
            (
                bson!({ "$lookup": { "from": "orders", "pipeline": [], "as": "o" } }),
                bson!({ "$lookup": { "from": "orders", "pipeline": [{ "$match": { "owner": 1 } }], "as": "o" } }),
            ),
            (
                bson!({ "$unionWith": { "coll": "orders", "pipeline": [{ "$match": { "$text": { "$search": "x" } } }] } }),
                bson!({ "$unionWith": { "coll": "orders", "pipeline": [{ "$match": { "$and": [{ "$text": { "$search": "x" } }, { "owner": 1 }] } }] } }),
            ),
            (
                bson!({ "$graphLookup": { "from": "orders", "startWith": "$a", "connectFromField": "b", "connectToField": "c", "as": "o" } }),
                bson!({ "$graphLookup": { "from": "orders", "startWith": "$a", "connectFromField": "b", "connectToField": "c", "as": "o", "restrictSearchWithMatch": { "owner": 1 } } }),
            ),
            (
                bson!({ "$graphLookup": { "from": "orders", "restrictSearchWithMatch": { "x": 5 }, "as": "o" } }),
                bson!({ "$graphLookup": { "from": "orders", "as": "o", "restrictSearchWithMatch": { "$and": [{ "x": 5 }, { "owner": 1 }] } } }),
            ),
            // At any depth.
            (
                bson!({ "$facet": { "a": [{ "$lookup": { "from": "cities", "pipeline": [{ "$unionWith": "people" }], "as": "c" } }], "b": [{ "$count": "n" }] } }),
                bson!({ "$facet": { "a": [{ "$lookup": { "from": "cities", "pipeline": [{ "$unionWith": { "coll": "people", "pipeline": [cut()] } }], "as": "c" } }], "b": [{ "$count": "n" }] } }),
            ),
            // A table which is seen whole, and rows which are written in the pipeline.
            (bson!({ "$unionWith": "cities" }), bson!({ "$unionWith": "cities" })),
            (
                bson!({ "$lookup": { "pipeline": [{ "$documents": [{ "a": 1 }] }], "as": "d" } }),
                bson!({ "$lookup": { "pipeline": [{ "$documents": [{ "a": 1 }] }], "as": "d" } }),
            ),
            (bson!({ "$group": { "_id": "$password" } }), bson!({ "$group": { "_id": "$password" } })),
        ] {
            assert_eq!(kept(bson!([stage.clone(), { "$limit": 1 }])), Ok(bson!([wanted, { "$limit": 1 }])), "{stage}");
        }
    }

    #[test]
    fn a_stage_which_asks_a_hidden_column_of_another_table_is_refused() {
        for stage in [
            bson!({ "$lookup": { "from": "people", "localField": "guess", "foreignField": "password", "as": "p" } }),
            bson!({ "$lookup": { "from": "people", "localField": "guess", "foreignField": "not_listed", "as": "p" } }),
            bson!({ "$lookup": { "from": "people", "localField": "guess", "foreignField": "address", "as": "p" } }),
            bson!({ "$lookup": { "from": "people", "pipeline": [{ "$match": { "password": "x" } }], "as": "p" } }),
            bson!({ "$lookup": { "from": "people", "pipeline": [{ "$match": { "name": "a" } }, { "$set": { "name": "$password" } }], "as": "p" } }),
            bson!({ "$lookup": { "from": "people", "pipeline": [{ "$planCacheStats": {} }], "as": "p" } }),
            bson!({ "$lookup": { "from": "orders", "pipeline": [{ "$collStats": { "count": {} } }], "as": "p" } }),
            bson!({ "$unionWith": { "coll": "people", "pipeline": [{ "$sort": { "password": 1 } }] } }),
            bson!({ "$graphLookup": { "from": "people", "connectFromField": "password", "connectToField": "_id", "as": "p" } }),
            bson!({ "$graphLookup": { "from": "people", "connectFromField": "_id", "connectToField": "not_listed", "as": "p" } }),
            bson!({ "$graphLookup": { "from": "people", "connectFromField": "_id", "connectToField": "_id", "restrictSearchWithMatch": { "password": { "$regex": "^a" } }, "as": "p" } }),
            bson!({ "$graphLookup": { "from": "people", "connectFromField": "_id", "connectToField": "_id", "restrictSearchWithMatch": { "$expr": { "$eq": ["$$ROOT", 1] } }, "as": "p" } }),
            // A table nobody looked at, and a stage which is not known.
            bson!({ "$unionWith": "nowhere" }),
            bson!({ "$somethingNew": { "pipeline": [{ "$lookup": { "from": "people", "as": "p" } }] } }),
        ] {
            assert!(kept(bson!([stage.clone()])).is_err(), "{stage}");
        }
    }

    #[test]
    fn the_rows_of_a_graph_are_cut_behind_it() {
        let stage = bson!({ "$graphLookup": { "from": "people", "startWith": "$a", "connectFromField": "_id", "connectToField": "_id", "as": "p", "depthField": "far" } });
        let Ok(Bson::Array(stages)) = kept(bson!([stage.clone()])) else { panic!("kept") };
        assert_eq!(stages[0], stage);
        let object = |path: &str| {
            let is_object = bson!({ "$eq": [{ "$type": "$$part0" }, "object"] });
            let of_one = bson!({ "$cond": [is_object, { "city": "$$part0.city" }, "$$REMOVE"] });
            bson!({ "$cond": [
                { "$isArray": [path] },
                { "$map": { "input": path, "as": "part0", "in": of_one.clone() } },
                { "$let": { "vars": { "part0": path }, "in": of_one } },
            ] })
        };
        assert_eq!(
            stages[1],
            bson!({ "$set": { "p": { "$map": { "input": "$p", "as": "row", "in": {
                "_id": "$$row._id", "address": object("$$row.address"), "far": "$$row.far", "name": "$$row.name",
            } } } } })
        );
    }
}
