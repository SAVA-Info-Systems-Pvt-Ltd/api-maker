//! What a request asks about. A group can hide columns of a table from its users ([`super::columns`]) : the rows they get
//! come without them. A question on a hidden column would tell its value all the same, one letter at a time : rows come
//! back for `{ "secret_note": { "$regex": "^a" } }`, or they do not. So the columns a request filters, sorts, groups or
//! finds a row by have to be ones its caller may read, on every API of a table with a schema, whatever its database is.
//! The conditions on another table (`{ "customer_id": { "email": … } }`, the `find` of an item of `deep`) are held to what
//! the groups say of that table.
//!
//! What is looked at is what the caller sent, before the hooks : what a hook or the owner of the rows adds is the
//! account's own. A request whose groups hide nothing costs a look at them.

use std::sync::Arc;

use bson::{Bson, Document, doc};

use super::{columns, flat, join, read, schema};
use crate::app::App;
use crate::aqp;
use crate::consts::{AccessType, InstanceApi, InstanceApiKind as Kind, status};
use crate::error::{Outcome, Thrown};
use crate::request::{AmData, ApiRequest};

/// Whether the groups of the caller may hide columns of the table of the request : only then is there anything to look at.
pub(super) fn may_be_hidden(am: &AmData) -> bool {
    am.common.api_access_type != AccessType::Public
        && am.schema.is_some()
        && columns::are_set(am.common.api_user.as_ref())
}

/// The columns of a table the groups of the caller do not let it read, and the ones it may.
struct Hidden<'u> {
    rules: Vec<&'u Document>,
    /// The hidden ones the schema has.
    columns: Vec<String>,
    /// What the schema says : a path into a column of free data (`meta.color`) is read as the column is.
    schema: &'u Document,
}

impl<'u> Hidden<'u> {
    /// `None` when every column of the table is there for the caller.
    fn of(am: &'u AmData, instance: &str, schema: &'u Document) -> Option<Self> {
        let rules = columns::rules_of(am.common.api_user.as_ref(), instance, schema);
        if rules.is_empty() {
            return None;
        }
        let columns: Vec<String> = schema::column_paths(schema)
            .into_iter()
            .filter(|path| rules.iter().any(|rules| !columns::may_read(rules, path)))
            .collect();
        (!columns.is_empty()).then_some(Self { rules, columns, schema })
    }

    /// Whether the caller may ask about a column : one its groups let it read, whole.
    fn check(&self, path: &str) -> Outcome<()> {
        let path = schema::json_column_of(self.schema.get("properties"), path).unwrap_or(path);
        if self.rules.iter().all(|rules| columns::may_read(rules, path)) {
            return Ok(());
        }
        // The name is told to who knows it : a column the caller may write.
        let is_known = self.rules.iter().any(|rules| columns::may_write(rules, path));
        Err(refused(is_known.then_some(path)))
    }

    /// Whether a name is a hidden column, a part of one, or holds one.
    fn covers(&self, path: &str) -> bool {
        let is_below = |of: &str, below: &str| below.strip_prefix(of).is_some_and(|rest| rest.starts_with('.'));
        self.columns.iter().any(|column| column == path || is_below(column, path) || is_below(path, column))
    }
}

fn refused(column: Option<&str>) -> Thrown {
    let message = match column {
        Some(column) => {
            format!("Your groups do not let you read \"{column}\", so a request can not filter, sort or group by it.")
        }
        None => "This request filters, sorts or groups by a column your groups do not let you read.".to_owned(),
    };
    Thrown::Errors(vec![doc! {
        "code": status::FORBIDDEN,
        "message": message,
        "type": "columnNotReadable",
        "action": "Ask by the columns the API gives you, or let the group read this one.",
    }])
}

/// The columns a request names in what it asks.
#[derive(Debug, Default, PartialEq, Eq)]
struct Named {
    paths: Vec<String>,
    /// What reads a row as a whole : `$where`, `$text`, `$$ROOT`.
    whole: bool,
}

impl Named {
    fn add(&mut self, path: &str) {
        // `items.0.price`, `tags.$[]` : a place in a list is no column.
        let steps: Vec<&str> = path
            .split('.')
            .take_while(|step| !step.starts_with('$'))
            .filter(|step| !step.is_empty() && !step.bytes().all(|byte| byte.is_ascii_digit()))
            .collect();
        let path = steps.join(".");
        if !path.is_empty() && !self.paths.contains(&path) {
            self.paths.push(path);
        }
    }

    /// The columns of a condition, its nested objects written as paths.
    fn find(&mut self, find: &Document, below: &str) {
        for (key, value) in find {
            if flat::is_logical(key) {
                let queries = value.as_array().into_iter().flatten().filter_map(Bson::as_document);
                queries.for_each(|query| self.find(query, below));
            } else if key == "$expr" {
                self.expression(value);
            } else if matches!(key.as_str(), "$where" | "$text" | "$jsonSchema") {
                self.whole = true;
            } else if !flat::is_operator(key) {
                let path = format!("{below}{key}");
                self.add(&path);
                self.operands(value, &path);
            }
        }
    }

    /// The conditions the operators of a column hold : the ones on the items of a list.
    fn operands(&mut self, value: &Bson, path: &str) {
        let Bson::Document(operators) = value else { return };
        for (operator, operand) in operators {
            match (operator.as_str(), operand) {
                ("$elemMatch", Bson::Document(query)) => self.find(query, &format!("{path}.")),
                ("$not", operand) => self.operands(operand, path),
                ("$all", Bson::Array(items)) => items.iter().for_each(|item| self.operands(item, path)),
                _ => {}
            }
        }
    }

    /// The columns an expression reads : `"$price"`, at any depth.
    fn expression(&mut self, value: &Bson) {
        match value {
            Bson::String(text) => match text.strip_prefix('$') {
                Some(variable) if variable.starts_with('$') => {
                    self.whole |= variable.starts_with("$ROOT") || variable.starts_with("$CURRENT");
                }
                Some(path) => self.add(path),
                None => {}
            },
            Bson::Array(items) => items.iter().for_each(|item| self.expression(item)),
            Bson::Document(parts) => {
                for (operator, operand) in parts {
                    match operator.as_str() {
                        "$literal" => {}
                        // A column by its name as a text.
                        "$getField" | "$setField" | "$unsetField" => {
                            let name = operand.as_document().and_then(|of| of.get("field")).unwrap_or(operand);
                            match name {
                                Bson::String(name) => self.add(name.trim_start_matches('$')),
                                _ => self.whole = true,
                            }
                            self.expression(operand);
                        }
                        _ => self.expression(operand),
                    }
                }
            }
            _ => {}
        }
    }

    /// The columns of a list of names : `a,b`, `["a", "b"]`, `{ a: 1 }`, `{ $rollup: ["a"] }`.
    fn list(&mut self, given: Option<&Bson>) {
        match given {
            Some(Bson::String(names)) => {
                names.split(',').for_each(|name| self.add(name.trim().trim_start_matches(['-', '+']).trim()));
            }
            Some(Bson::Array(items)) => items.iter().for_each(|item| self.list(Some(item))),
            Some(Bson::Document(keys)) => {
                for (key, value) in keys {
                    if flat::is_operator(key) { self.list(Some(value)) } else { self.add(key) }
                }
            }
            _ => {}
        }
    }

    /// What a projection asks : the items of a list it takes (`$elemMatch`), a column under the name of another one
    /// (`{ name: "$secret" }`).
    fn selection(&mut self, given: Option<&Bson>) {
        let Some(Bson::Document(selected)) = given else { return };
        for (path, shaped) in selected {
            match shaped {
                Bson::Document(shape) if shape.contains_key("$elemMatch") => self.operands(shaped, path),
                Bson::Document(shape) if shape.contains_key("$slice") || shape.contains_key("$meta") => {}
                Bson::String(_) | Bson::Document(_) | Bson::Array(_) => self.expression(shaped),
                _ => {}
            }
        }
    }

    /// The conditions of an operation on a list : on the items it takes away (`queryToRemove`), on the ones it changes
    /// (`arrayFilters`, each by the name the paths of `dataToSet` give the items : `items.$[item].price`).
    fn list_operation(&mut self, operation: &Document) {
        let path = operation.get_str("path").unwrap_or_default();
        if let Ok(query) = operation.get_document("queryToRemove") {
            self.find(query, &format!("{path}."));
        }
        let set: Vec<&String> = operation.get_document("dataToSet").map(|set| set.keys().collect()).unwrap_or_default();
        for filter in operation.get_array("arrayFilters").into_iter().flatten().filter_map(Bson::as_document) {
            let mut of_items = Self::default();
            of_items.find(filter, "");
            self.whole |= of_items.whole;
            for named in of_items.paths {
                let (item, column) = named.split_once('.').unwrap_or((named.as_str(), ""));
                let list = set.iter().find_map(|path| Some(path.split_once(&format!(".$[{item}]"))?.0));
                match list {
                    Some(list) => self.add(&format!("{list}.{column}")),
                    None => self.add(&format!("{path}.{column}")),
                }
            }
        }
    }

    /// What a query asks : its conditions, its order, its groups.
    fn query(&mut self, query: &Document) -> Outcome<()> {
        for name in ["find", "having"] {
            if let Some(find) = query.get(name).filter(|find| matches!(find, Bson::Document(_))) {
                let mut find = find.clone();
                let flat = flat::flatten(&mut find, false)?;
                self.find(&flat, "");
            }
        }
        for name in read::sort_of(query.get("sort")).keys() {
            self.add(name);
        }
        for name in ["groupBy", "distinct"] {
            self.list(query.get(name));
        }
        self.selection(query.get("select"));
        Ok(())
    }
}

/// Refuses a request which asks about a column its caller may not read.
///
/// # Errors
///
/// An error for the caller (403).
pub(super) async fn check(app: &App, request: &mut ApiRequest, am: &AmData, api: InstanceApi) -> Outcome<()> {
    let Some(root) = am.schema.clone() else { return Ok(()) };
    let instance = am.instance.get_str("name").unwrap_or_default().to_owned();
    if api.kind == Kind::Aggregate {
        return pipeline(am, &instance, &root, &mut request.body);
    }
    let mut named = Named::default();
    match api.kind {
        Kind::GetAll | Kind::GetAllStream | Kind::Distinct => {
            let mut sent = request.query.as_document().cloned().unwrap_or_default();
            // A query which can not be read is refused by the API, in its words.
            if let Ok(query) = aqp::read(&mut sent, &[], read::aqp_context(am)) {
                named.query(&query)?;
            }
        }
        Kind::GetById | Kind::UpdateById | Kind::ReplaceById | Kind::DeleteById => {
            // The row can be asked for by another column than its key.
            let key = request.param("primaryKey").map(str::trim).filter(|key| !key.is_empty());
            if let Some(key) = key.filter(|key| schema::primary_key(&root).as_deref() != Some(*key)) {
                named.add(key);
            }
        }
        Kind::Query
        | Kind::QueryStream
        | Kind::Count
        | Kind::DistinctQuery
        | Kind::QueryDelete
        | Kind::UpdateMany
        | Kind::ArrayOperations => {
            if let Bson::Document(body) = &request.body {
                named.query(body)?;
                let operations = body.get_array("operations").into_iter().flatten().filter_map(Bson::as_document);
                operations.for_each(|operation| named.list_operation(operation));
            }
        }
        Kind::BulkInsert | Kind::MasterSave | Kind::Aggregate => {}
    }
    held(app, am, &root, &instance, &named).await
}

/// Refuses the conditions and the order of an item of `deep`, which are asked of the table it reads.
///
/// # Errors
///
/// An error for the caller (403).
pub(super) async fn check_deep(app: &App, am: &AmData, item: &Document, target: Option<&Arc<Document>>) -> Outcome<()> {
    if am.common.api_access_type == AccessType::Public || !columns::are_set(am.common.api_user.as_ref()) {
        return Ok(());
    }
    let Some(target) = target else { return Ok(()) };
    let mut named = Named::default();
    named.query(item)?;
    let instance = target.get_str("instanceName").unwrap_or_default().to_owned();
    held(app, am, target, &instance, &named).await
}

/// Holds the columns a request names to what the groups of its caller say of each table they are in.
async fn held(app: &App, am: &AmData, root: &Arc<Document>, instance: &str, named: &Named) -> Outcome<()> {
    let of_table = Hidden::of(am, instance, root);
    if let (true, Some(_)) = (named.whole, &of_table) {
        return Err(refused(None));
    }
    for path in &named.paths {
        let steps: Vec<&str> = path.split('.').collect();
        // The tables the path goes through : a condition on a column of the customer of an order. A column no table has is
        // refused as a hidden one : what is there is not told.
        let divisions = match join::divide(app, am, &steps, Arc::clone(root)).await {
            Ok(divisions) => divisions,
            Err(_) if of_table.is_some() => return Err(refused(None)),
            Err(_) => continue,
        };
        for (at, division) in divisions.iter().enumerate() {
            if at == 0 {
                if let Some(hidden) = &of_table {
                    hidden.check(&division.path)?;
                }
            } else if let Some(hidden) = Hidden::of(am, &division.instance_name, &division.schema) {
                hidden.check(&division.path)?;
            }
        }
    }
    Ok(())
}

/// An aggregation of MongoDB works on rows without the hidden columns, and is refused when it names one : a pipeline can
/// give a column any name.
fn pipeline(am: &AmData, instance: &str, root: &Document, body: &mut Bson) -> Outcome<()> {
    /// Stages which have to be the first one.
    const ONLY_FIRST: [&str; 6] =
        ["$geoNear", "$search", "$searchMeta", "$vectorSearch", "$rankFusion", "$changeStream"];
    let Bson::Array(stages) = body else { return Ok(()) };
    let documents: Vec<Document> = stages.iter().filter_map(Bson::as_document).cloned().collect();
    let table = root.get_str("collectionName").unwrap_or_default();
    let hidden = Hidden::of(am, instance, root);
    // Another table read on the way, or this one once more : its hidden columns would come back under another name.
    for other in super::pipeline::read_by(&documents) {
        let mut of = doc! { "collectionName": &other.collection };
        of.insert(
            "databaseName",
            other.database.as_deref().unwrap_or_else(|| root.get_str("databaseName").unwrap_or_default()),
        );
        let hides = if other.database.is_none() && other.collection == table {
            hidden.is_some()
        } else {
            columns::rules_of(am.common.api_user.as_ref(), instance, &of)
                .iter()
                .any(|rules| rules.iter().any(|(path, _)| !columns::may_read(rules, path)))
        };
        if hides {
            return Err(refused(None));
        }
    }
    let Some(hidden) = hidden else { return Ok(()) };
    let mut named = Named::default();
    for stage in &documents {
        for (operator, given) in stage {
            match operator.as_str() {
                "$match" => {
                    let mut find = given.clone();
                    if let Ok(flat) = flat::flatten(&mut find, false) {
                        named.find(&flat, "");
                    }
                }
                "$sort" | "$sortByCount" | "$unset" | "$project" | "$group" | "$bucket" | "$bucketAuto" | "$set"
                | "$addFields" => {
                    if operator == "$sort" {
                        named.list(Some(given));
                    }
                    named.expression(given);
                }
                _ => named.expression(given),
            }
        }
    }
    if let Some(path) = named.paths.iter().find(|path| hidden.covers(path)) {
        return hidden.check(path);
    }
    let without: Document = hidden.columns.iter().map(|column| (column.clone(), Bson::Int32(0))).collect();
    let starts_alone = documents
        .first()
        .and_then(|stage| stage.keys().next())
        .is_some_and(|stage| ONLY_FIRST.contains(&stage.as_str()));
    stages.insert(usize::from(starts_alone), Bson::Document(doc! { "$project": outermost(without) }));
    Ok(())
}

/// A projection which leaves columns out names each once : not `address` and `address.city`.
fn outermost(without: Document) -> Document {
    let names: Vec<String> = without.keys().cloned().collect();
    let is_inside = |name: &str| {
        names.iter().any(|other| name.strip_prefix(other.as_str()).is_some_and(|rest| rest.starts_with('.')))
    };
    without.into_iter().filter(|(name, _)| !is_inside(name)).collect()
}

#[cfg(test)]
mod tests {
    use bson::bson;

    use super::*;

    fn named(query: &Bson) -> Named {
        let mut named = Named::default();
        named.query(query.as_document().expect("a query")).expect("read");
        named
    }

    #[test]
    fn the_columns_a_query_asks_about() {
        for (query, expected) in [
            (bson!({ "find": { "a": 1, "b": { "$gt": 1 } } }), vec!["a", "b"]),
            (bson!({ "find": { "$and": [{ "a": 1 }, { "$or": [{ "b": 2 }, { "c.d": 3 }] }] } }), vec!["a", "b", "c.d"]),
            (bson!({ "find": { "address": { "city": "Pune" } } }), vec!["address.city"]),
            (
                bson!({ "find": { "items": { "$elemMatch": { "price": { "$gt": 5 }, "tax.rate": 1 } } } }),
                vec!["items", "items.price", "items.tax.rate"],
            ),
            (bson!({ "find": { "tags": { "$not": { "$elemMatch": { "secret": 1 } } } } }), vec!["tags", "tags.secret"]),
            (bson!({ "find": { "items.0.price": 1 } }), vec!["items.price"]),
            (
                bson!({ "find": { "$expr": { "$gt": ["$spent", { "$multiply": ["$budget", 2] }] } } }),
                vec!["spent", "budget"],
            ),
            (bson!({ "find": { "$expr": { "$eq": [{ "$getField": "note" }, { "$literal": "$no" }] } } }), vec!["note"]),
            (bson!({ "sort": "-age, name" }), vec!["age", "name"]),
            (bson!({ "sort": { "age": -1 } }), vec!["age"]),
            (bson!({ "groupBy": "a,b" }), vec!["a", "b"]),
            (bson!({ "groupBy": [{ "$rollup": ["a", "b"] }, "c"] }), vec!["a", "b", "c"]),
            (bson!({ "having": { "total": { "$gt": 5 } }, "distinct": ["x"] }), vec!["total", "x"]),
            // What is given back is no question : the rows come without what is hidden.
            (bson!({ "select": { "a": 1, "b": 0 }, "limit": 5 }), vec![]),
            (
                bson!({ "select": { "name": "$secret", "items": { "$elemMatch": { "price": 5 } } } }),
                vec!["secret", "items.price"],
            ),
        ] {
            assert_eq!(
                named(&query),
                Named { paths: expected.into_iter().map(str::to_owned).collect(), whole: false },
                "{query}"
            );
        }
        for whole in [
            bson!({ "$where": "this.a" }),
            bson!({ "$text": { "$search": "x" } }),
            bson!({ "$expr": { "$eq": ["$$ROOT", 1] } }),
        ] {
            assert!(named(&bson!({ "find": whole.clone() })).whole, "{whole}");
        }
    }

    #[test]
    fn the_conditions_of_operations_on_lists() {
        for (operation, expected) in [
            (bson!({ "operation": "push", "path": "items", "dataToPush": { "price": 5 } }), vec![]),
            (
                bson!({ "operation": "pull", "path": "items", "queryToRemove": { "price": { "$gt": 5 } } }),
                vec!["items.price"],
            ),
            (
                bson!({ "operation": "set", "dataToSet": { "items.$[item].name": "x" }, "arrayFilters": [{ "item.price": 5 }] }),
                vec!["items.price"],
            ),
            (
                bson!({ "operation": "set", "path": "tags", "dataToSet": { "tags.$[tag]": "x" }, "arrayFilters": [{ "tag": "y" }] }),
                vec!["tags"],
            ),
        ] {
            let mut named = Named::default();
            named.list_operation(operation.as_document().expect("an operation"));
            assert_eq!(
                named,
                Named { paths: expected.into_iter().map(str::to_owned).collect(), whole: false },
                "{operation}"
            );
        }
    }

    #[test]
    fn a_projection_names_what_it_leaves_out_once() {
        assert_eq!(
            outermost(doc! { "address": 0, "address.city": 0, "addresses": 0 }),
            doc! { "address": 0, "addresses": 0 }
        );
    }
}
