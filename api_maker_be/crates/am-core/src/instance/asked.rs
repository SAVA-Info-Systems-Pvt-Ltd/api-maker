//! What a request asks about. A group can hide columns of a table from its users ([`super::columns`]) : the rows they get
//! come without them. A question on a hidden column would tell its value all the same, one letter at a time : rows come
//! back for `{ "secret_note": { "$regex": "^a" } }`, or they do not. So the columns a request filters, sorts, groups or
//! finds a row by have to be ones its caller may read, on every API of a table with a schema, whatever its database is.
//! The conditions on another table (`{ "customer_id": { "email": … } }`, the `find` of an item of `deep`) are held to what
//! the groups say of that table.
//!
//! A pipeline of MongoDB is kept to what its caller sees, of its own table and of the ones it reads besides ([`super::seen`]).
//!
//! What is looked at is what the caller sent, before the hooks : what a hook or the owner of the rows adds is the
//! account's own. A request whose groups hide nothing costs a look at them.

use std::sync::Arc;

use bson::{Bson, Document, doc};

use super::seen::{Columns, View, Views, keep, keep_joins};
use super::{access, columns, context, flat, join, pipeline, read, row_owner, schema};
use crate::app::App;
use crate::aqp;
use crate::consts::{AccessType, ApiCategory, InstanceApi, InstanceApiKind as Kind, status};
use crate::error::{Outcome, Thrown};
use crate::request::{AmData, ApiRequest, Common};

/// Whether there is anything to look at : the groups of the caller may hide columns of the table of the request, or a pipeline
/// goes to other tables.
pub(super) fn is_due(request: &ApiRequest, am: &AmData, api: InstanceApi) -> bool {
    may_be_hidden(am) || (api.kind == Kind::Aggregate && am.is_documents() && goes_elsewhere(&request.body))
}

/// Whether the groups of the caller may hide columns of the table of the request.
fn may_be_hidden(am: &AmData) -> bool {
    am.common.api_access_type != AccessType::Public
        && am.schema.is_some()
        && columns::are_set(am.common.api_user.as_ref())
}

/// Whether a pipeline reads or writes another table than its own.
fn goes_elsewhere(stages: &Bson) -> bool {
    let stages: Vec<Document> =
        stages.as_array().into_iter().flatten().filter_map(Bson::as_document).cloned().collect();
    !pipeline::read_by(&stages).is_empty() || pipeline::written_by(&stages).is_some()
}

/// The columns of a table the groups of the caller do not let it read, and the ones it may.
struct Hidden<'u> {
    rules: Vec<&'u Document>,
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
        let is_hidden = |path: &String| rules.iter().any(|rules| !columns::may_read(rules, path));
        schema::column_paths(schema).iter().any(is_hidden).then_some(Self { rules, schema })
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
}

pub(super) fn refused(column: Option<&str>) -> Thrown {
    let message = match column {
        Some(column) => {
            format!("Your groups do not let you read \"{column}\", so a request can not filter, sort or group by it.")
        }
        None => "This request filters, sorts or groups by a column your groups do not let you read.".to_owned(),
    };
    not_readable(message, "Ask by the columns the API gives you, or let the group read this one.")
}

pub(super) fn not_readable(message: String, action: &str) -> Thrown {
    Thrown::Errors(vec![doc! {
        "code": status::FORBIDDEN,
        "message": message,
        "type": "columnNotReadable",
        "action": action,
    }])
}

/// The columns a request names in what it asks.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Named {
    pub(super) paths: Vec<String>,
    /// What reads a row as a whole : `$where`, `$text`, `$$ROOT`.
    whole: bool,
    /// The values the index holds which a row was found by (`{ $meta: "indexKey" }`), whatever was left out of the row since.
    pub(super) index_key: bool,
    /// The rows close to a place, without the column which says where they are (`$geoNear` with no `key`).
    pub(super) unnamed_place: bool,
}

impl Named {
    pub(super) fn add(&mut self, path: &str) {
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
            } else if flat::is_operator(key) {
                // `$where`, `$text`, `$jsonSchema`, and the ones MongoDB takes though nobody writes them down
                // (`$_internalSchemaXor: [{ … }]`) : they can ask every column. These ask none.
                self.whole |= !matches!(key.as_str(), "$comment" | "$sampleRate" | "$alwaysTrue" | "$alwaysFalse");
            } else {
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
                        "$meta" => self.index_key |= operand.as_str() == Some("indexKey"),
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

    /// Whether nothing is asked but columns which `may_be_asked`.
    pub(super) fn keeps_to(&self, may_be_asked: impl Fn(&str) -> bool) -> bool {
        !self.whole && !self.index_key && self.paths.iter().all(|path| may_be_asked(path))
    }

    /// What a stage of an aggregation asks of the rows it gets. (What it asks of another table is looked at with that table :
    /// [`super::seen`].)
    pub(super) fn stage(&mut self, stage: &Document) {
        for (operator, given) in stage {
            let of = |name: &str| given.as_document().and_then(|given| given.get(name));
            match operator.as_str() {
                "$match" => self.condition(given),
                "$sort" => {
                    read::sort_of(Some(given)).keys().for_each(|name| self.add(name));
                    self.expression(given);
                }
                // The stages which find the rows themselves : their conditions, and the columns they find by.
                "$geoNear" => {
                    of("query").into_iter().for_each(|query| self.condition(query));
                    match of("key").and_then(Bson::as_str) {
                        Some(key) => self.add(key),
                        None => self.unnamed_place = true,
                    }
                    self.expression(given);
                }
                "$search" | "$searchBeta" | "$searchMeta" => {
                    let mut search = Self::default();
                    search.search(given);
                    // One which names no column asks all the columns of its index.
                    self.whole |= search.whole || search.paths.is_empty();
                    search.paths.iter().for_each(|path| self.add(path));
                }
                "$vectorSearch" => {
                    ["filter", "parentFilter"].into_iter().filter_map(of).for_each(|filter| self.condition(filter));
                    self.search_path(of("path").unwrap_or(&Bson::Null));
                }
                "$rankFusion" | "$scoreFusion" => {
                    let pipelines = of("input").and_then(Bson::as_document).and_then(|input| input.get("pipelines"));
                    let pipelines = pipelines.and_then(Bson::as_document).into_iter().flat_map(Document::values);
                    let stages = pipelines.filter_map(Bson::as_array).flatten().filter_map(Bson::as_document);
                    stages.for_each(|stage| self.stage(stage));
                    self.expression(given);
                }
                // The stages which go to other tables : what they hand on of the rows.
                "$lookup" => {
                    of("localField").and_then(Bson::as_str).into_iter().for_each(|column| self.add(column));
                    of("let").into_iter().for_each(|variables| self.expression(variables));
                }
                "$graphLookup" => of("startWith").into_iter().for_each(|start| self.expression(start)),
                "$merge" => of("let").into_iter().for_each(|variables| self.expression(variables)),
                "$unionWith" | "$out" => {}
                "$facet" => {
                    let pipelines = given.as_document().into_iter().flat_map(Document::values);
                    let stages = pipelines.filter_map(Bson::as_array).flatten().filter_map(Bson::as_document);
                    stages.for_each(|stage| self.stage(stage));
                }
                _ => self.expression(given),
            }
        }
    }

    /// A condition as a stage has it, its nested objects written as paths.
    pub(super) fn condition(&mut self, given: &Bson) {
        match flat::flatten(&mut given.clone(), false) {
            Ok(flat) => self.find(&flat, ""),
            Err(_) => self.whole = true,
        }
    }

    /// The columns a search of Atlas asks : each of its operators names them by a `path`, at any depth. One which asks in a language
    /// of its own (`queryString`), by rows which are like the wanted ones, or by a pattern of names can ask every column.
    fn search(&mut self, given: &Bson) {
        match given {
            Bson::Array(items) => items.iter().for_each(|item| self.search(item)),
            Bson::Document(parts) => {
                for (name, part) in parts {
                    match name.as_str() {
                        "queryString" | "moreLikeThis" => self.whole = true,
                        "sort" => self.list(Some(part)),
                        name if name == "path" || name.ends_with("Path") => self.search_path(part),
                        _ => self.search(part),
                    }
                }
            }
            _ => {}
        }
    }

    /// The `path` of a search : `"title"`, `["title", "note"]`, `{ value: "title", multi: "english" }`, `{ wildcard: "t*" }`.
    fn search_path(&mut self, path: &Bson) {
        match path {
            Bson::String(path) => self.add(path),
            Bson::Array(paths) => paths.iter().for_each(|path| self.search_path(path)),
            other => match other.as_document().and_then(|path| path.get_str("value").ok()) {
                Some(path) => self.add(path),
                None => self.whole = true,
            },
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
pub(super) async fn check(app: &Arc<App>, request: &mut ApiRequest, am: &AmData, api: InstanceApi) -> Outcome<()> {
    if api.kind == Kind::Aggregate {
        return of_pipeline(app, request, am).await;
    }
    let Some(root) = am.schema.clone() else { return Ok(()) };
    let instance = am.instance.get_str("name").unwrap_or_default().to_owned();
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

/// Keeps an aggregation of MongoDB to what its caller sees : the rows it works on are without the columns the groups do not let
/// the caller read, and so are the ones it reads of other tables. A pipeline can give a column any name, so one which asks a
/// hidden column is refused. A table the caller may not read at all, or not write, is no table of its pipeline.
async fn of_pipeline(app: &Arc<App>, request: &mut ApiRequest, am: &AmData) -> Outcome<()> {
    let Bson::Array(stages) = &request.body else { return Ok(()) };
    let documents: Vec<Document> = stages.iter().filter_map(Bson::as_document).cloned().collect();
    let mut views = Views::new();
    for other in pipeline::read_by(&documents) {
        let view = view_of(app, request, am, &other).await?;
        views.insert(other, view);
    }
    if let Some(into) = pipeline::written_by(&documents) {
        let replaces = documents.last().is_some_and(|last| last.contains_key("$out"));
        may_write(app, request, am, &into, replaces).await?;
    }
    let mut own = View::default();
    let mut places = Vec::new();
    if may_be_hidden(am)
        && let Some(root) = am.schema.as_deref()
    {
        let instance = am.instance.get_str("name").unwrap_or_default();
        own.columns = Columns::of(&columns::rules_of(am.common.api_user.as_ref(), instance, root), Some(root));
        let nears_by_index =
            |stage: &Document| stage.get_document("$geoNear").is_ok_and(|near| !near.contains_key("key"));
        if own.columns.is_some() && documents.first().is_some_and(nears_by_index) {
            places = places_of(app, am).await?;
        }
    }
    let Bson::Array(stages) = &mut request.body else { return Ok(()) };
    keep(stages, &own, &places)?;
    keep_joins(stages, &views)
}

/// The database of another table as its settings and the groups know it : an account can call a database by another name.
fn database_of(am: &AmData, other: &pipeline::Named) -> String {
    let own = am.common.base_param("dbEnvironment");
    let Some(real) = other.database.as_deref() else { return own.to_owned() };
    if real == am.common.base_param("dbUser") {
        return own.to_owned();
    }
    let instance = am.instance.get_str("name").unwrap_or_default();
    let masking = am.common.user.get_document("databaseNameMasking").into_iter().flatten();
    let mut names =
        masking.filter(|(_, name)| name.as_str() == Some(real)).filter_map(|(called, _)| called.split_once(':'));
    names.find(|(of, _)| *of == instance).map_or(real, |(_, called)| called).to_owned()
}

/// What the caller sees of another table a pipeline reads : what the APIs of that table give it. (Code of the account reaches
/// every table and every row, with the columns the groups of the token it carries let it read.)
///
/// # Errors
///
/// A table none of whose APIs which read rows is open to the caller (403).
async fn view_of(app: &Arc<App>, request: &ApiRequest, am: &AmData, other: &pipeline::Named) -> Outcome<View> {
    let (instance, database) = (am.instance.get_str("name").unwrap_or_default(), database_of(am, other));
    let mut view = View::default();
    if am.common.internals.serves_a_caller() {
        let mut open = None;
        for kind in [Kind::Query, Kind::Aggregate, Kind::GetAll] {
            open = as_an_api_of(app, request, am, (&database, &other.collection), kind).await?;
            if open.is_some() {
                break;
            }
        }
        let Some(of_table) = open else {
            return Err(not_open(&other.collection, "read", "join", "the query API"));
        };
        view.rows = row_owner::scope(app, &of_table).await?.map(|scope| scope.seen_rows());
        if of_table.api_access_type == AccessType::Public {
            return Ok(view);
        }
    }
    let table = doc! { "databaseName": &database, "collectionName": &other.collection };
    let rules = columns::rules_of(am.common.api_user.as_ref(), instance, &table);
    if !rules.is_empty() {
        let schema = schema_of(app, am, &database, &other.collection).await?;
        view.columns = Columns::of(&rules, schema.as_deref());
    }
    Ok(view)
}

/// Whether the caller may write what a pipeline writes : any row of the table, with any column.
///
/// # Errors
///
/// A table whose rows or columns are not all for the caller to write (403).
async fn may_write(
    app: &Arc<App>,
    request: &ApiRequest,
    am: &AmData,
    into: &pipeline::Named,
    replaces: bool,
) -> Outcome<()> {
    let (instance, database) = (am.instance.get_str("name").unwrap_or_default(), database_of(am, into));
    if am.common.internals.serves_a_caller() {
        // `$out` takes every row away first, and `$merge` changes the ones it finds.
        let (more, apis) = match replaces {
            true => (Kind::QueryDelete, "the APIs which save and remove rows"),
            false => (Kind::UpdateMany, "the APIs which save and update rows"),
        };
        for kind in [Kind::BulkInsert, more] {
            let Some(of_table) = as_an_api_of(app, request, am, (&database, &into.collection), kind).await? else {
                return Err(not_open(&into.collection, "write", "write to", apis));
            };
            if row_owner::scope(app, &of_table).await?.is_some() {
                return Err(not_readable(
                    format!(
                        "You write your own rows of \"{}\" only, and a pipeline can not be limited to them.",
                        into.collection
                    ),
                    "Save the rows with the APIs of that table.",
                ));
            }
            if super::server_writes::for_a_caller(&of_table).is_some() {
                return Err(not_readable(
                    format!(
                        "Columns of \"{}\" are written by its server, and a pipeline would write them.",
                        into.collection
                    ),
                    "Save the rows with the APIs of that table.",
                ));
            }
        }
    }
    let table = doc! { "databaseName": &database, "collectionName": &into.collection };
    let rules = columns::rules_of(am.common.api_user.as_ref(), instance, &table);
    if rules.is_empty() {
        return Ok(());
    }
    let schema = schema_of(app, am, &database, &into.collection).await?;
    let known = schema.as_deref().map(schema::column_paths).unwrap_or_default();
    let listed = rules.iter().flat_map(|rules| rules.keys().cloned());
    let is_open =
        |path: &String| rules.iter().all(|rules| columns::may_write(rules, path) && columns::may_read(rules, path));
    if listed.chain(known).all(|path| is_open(&path)) {
        return Ok(());
    }
    Err(not_readable(
        format!(
            "Your groups do not let you read and write every column of \"{}\", and a pipeline can write any of them.",
            into.collection
        ),
        "Save the rows with the APIs of that table, or let the group write every column of it.",
    ))
}

/// A table which is not open to the caller, for a stage which goes there.
fn not_open(table: &str, may_not: &str, stage: &str, apis: &str) -> Thrown {
    Thrown::Errors(vec![doc! {
        "code": status::FORBIDDEN,
        "message": format!("You may not {may_not} the table \"{table}\", so a pipeline can not {stage} it."),
        "type": "tableNotOpen",
        "action": format!("Let the group call {apis} of that table, or run the pipeline in a custom API and answer what the caller may see."),
    }])
}

/// The schema of another table of the instance.
async fn schema_of(app: &App, am: &AmData, database: &str, table: &str) -> Outcome<Option<Arc<Document>>> {
    let instance = am.instance.get_str("name").unwrap_or_default();
    context::schema(app, am.common.api_path(), instance, database, table).await
}

/// The request as one for an API of another table (`(database, name)`), when that API lets its caller through : the groups, the
/// tokens of persons, and what the settings of the table say. `None` when it does not.
async fn as_an_api_of(
    app: &Arc<App>,
    request: &ApiRequest,
    am: &AmData,
    (database, table): (&str, &str),
    kind: Kind,
) -> Outcome<Option<Common>> {
    // (What MongoDB keeps for itself is no table of anybody.)
    if table.starts_with("system.") {
        return Ok(None);
    }
    let instance = am.instance.get_str("name").unwrap_or_default();
    let names = context::Names { api_path: am.common.api_path(), instance, database, collection: table };
    for schema in [true, false] {
        let api = InstanceApi { kind, schema };
        let context = context::resolve_kept(app, names, api).await?;
        let Some(described) = context.api.clone() else { continue };
        let mut common = Common::of_account(Arc::clone(&am.common.user));
        common.api_category = ApiCategory::Instances;
        common.secret.clone_from(&am.common.secret);
        common.internals = am.common.internals.clone();
        common.base_params.clone_from(&am.common.base_params);
        common.base_params.extend(doc! { "dbEnvironment": database, "dbUser": &context.db_user, "collection": table });
        common.api_access_type = described.access_type;
        common.api = described;
        common.api_settings = Arc::clone(&context.api_settings);
        common.hooks.row_owner.clone_from(&context.row_owner);
        common.hooks.server_writes.clone_from(&context.server_writes);
        match access::check(app, request, &mut common).await {
            Ok(access::Checked::Allowed) => return Ok(Some(common)),
            Ok(access::Checked::NotDone(what)) => return Err(Thrown::NotDone(what)),
            // (Refused. What failed is an error of this request too.)
            Err(Thrown::Errors(_)) => {}
            Err(thrown) => return Err(thrown),
        }
    }
    Ok(None)
}

/// The columns of the table MongoDB has an index of places for : `$geoNear` goes by it, and only has to name it when there are
/// several.
async fn places_of(app: &App, am: &AmData) -> Outcome<Vec<String>> {
    let (database, table) = (am.common.base_param("dbUser"), am.common.base_param("collection"));
    let indexes = am.engine.catalog().indexes(app, am, database, table).await?;
    let columns = indexes.iter().flat_map(|index| &index.key);
    let is_of_places = |kind: &Bson| kind.as_str().is_some_and(|kind| kind.starts_with("2d"));
    Ok(columns.filter(|(_, kind)| is_of_places(kind)).map(|(column, _)| column.clone()).collect())
}

/// How many stages at the start only choose among the rows and order them, asking nothing but columns which `may_be_asked` :
/// they hand the rows on as they are, and what leaves columns out of these can as well come behind them.
pub(crate) fn choosing<'s>(stages: impl Iterator<Item = &'s Document>, may_be_asked: impl Fn(&str) -> bool) -> usize {
    let chooses = |stage: &&Document| {
        let mut named = Named::default();
        named.stage(stage);
        stage.keys().all(|name| matches!(name.as_str(), "$match" | "$sort" | "$limit" | "$skip" | "$sample"))
            && named.keeps_to(&may_be_asked)
    };
    stages.take_while(chooses).count()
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
                Named { paths: expected.into_iter().map(str::to_owned).collect(), ..Named::default() },
                "{query}"
            );
        }
        for whole in [
            bson!({ "$where": "this.a" }),
            bson!({ "$text": { "$search": "x" } }),
            bson!({ "$expr": { "$eq": ["$$ROOT", 1] } }),
            bson!({ "$_internalSchemaXor": [{ "a": 1 }] }),
            bson!({ "$_internalPath": { "a": 1 } }),
        ] {
            assert!(named(&bson!({ "find": whole.clone() })).whole, "{whole}");
        }
        assert!(!named(&bson!({ "find": { "$comment": "nightly", "$sampleRate": 0.5 } })).whole);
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
                Named { paths: expected.into_iter().map(str::to_owned).collect(), ..Named::default() },
                "{operation}"
            );
        }
    }

    /// Where the projection goes in a pipeline of a table whose `password`, `count`, `address.code` and `spot` are hidden. `None` : it
    /// needs none. `Err` : the pipeline is refused, with 403.
    fn place(stages: &Bson) -> Result<Option<usize>, String> {
        let readable = || doc! { "allowRead": true };
        let rules = doc! { "name": readable(), "age": readable(), "address": readable(), "address.city": readable(), "place": readable() };
        let schema = doc! { "properties": {
            "name": "string", "age": "number", "address": { "city": "string", "code": "string" }, "place": ["number"], "password": "string",
            "count": "number", "spot": ["number"],
        } };
        let view = View { rows: None, columns: Columns::of(&[&rules], Some(&schema)) };
        let before = stages.as_array().cloned().unwrap_or_default();
        let mut after = before.clone();
        keep(&mut after, &view, &[]).map_err(|thrown| match thrown {
            Thrown::Errors(errors) => {
                assert_eq!(errors[0].get("code"), Some(&Bson::from(status::FORBIDDEN)));
                errors[0].get_str("message").unwrap_or_default().to_owned()
            }
            other => panic!("{other:?}"),
        })?;
        Ok(after
            .iter()
            .zip(before.iter().chain(std::iter::repeat(&Bson::Null)))
            .position(|(after, before)| after != before))
    }

    #[test]
    fn the_stages_at_the_start_of_a_pipeline_stay_there() {
        for (stages, wanted) in [
            (bson!([]), Some(0)),
            (bson!([{ "$group": { "_id": "$name" } }]), Some(0)),
            // MongoDB reads an index for these, as long as nothing is in front of them.
            (bson!([{ "$match": { "name": "a" } }, { "$sort": { "age": -1 } }, { "$limit": 5 }]), Some(3)),
            (bson!([{ "$sort": "-age,name" }, { "$skip": 5 }, { "$group": { "_id": "$age" } }]), Some(2)),
            (
                bson!([{ "$sample": { "size": 5 } }, { "$project": { "name": 1 } }, { "$match": { "name": "a" } }]),
                Some(1),
            ),
            // What looks at whole rows gets them without the hidden columns.
            (bson!([{ "$match": { "age": 5 } }, { "$match": { "$expr": { "$ne": ["$$ROOT", 1] } } }]), Some(1)),
            (bson!([{ "$match": { "$jsonSchema": { "required": ["password"] } } }]), Some(0)),
            (bson!([{ "$match": { "$_internalSchemaXor": [{ "password": "x" }] } }]), Some(0)),
            // A column with a hidden one in it may be asked, without that one.
            (bson!([{ "$match": { "address": { "$ne": Bson::Null } } }, { "$limit": 5 }]), Some(0)),
            (bson!([{ "$match": { "address.city": "Pune" } }, { "$limit": 5 }]), Some(2)),
            // MongoDB takes these in the first place only.
            (bson!([{ "$geoNear": { "key": "place", "query": { "age": 5 } } }, { "$limit": 5 }]), Some(2)),
            (bson!([{ "$search": { "text": { "path": "name", "query": "a" } } }, { "$limit": 5 }]), Some(2)),
            (bson!([{ "$vectorSearch": { "path": "name", "filter": { "age": { "$gt": 5 } } } }]), Some(1)),
            (bson!([{ "$rankFusion": { "input": { "pipelines": { "a": [{ "$sort": { "age": 1 } }] } } } }]), Some(1)),
            // They give no row : what they tell can have the name of a hidden column.
            (bson!([{ "$collStats": { "count": {} } }, { "$project": { "rows": "$count" } }]), None),
            (bson!([{ "$indexStats": {} }]), None),
            (bson!([{ "$listSearchIndexes": {} }]), None),
            (bson!([{ "$searchMeta": { "exists": { "path": "name" } } }]), None),
        ] {
            assert_eq!(place(&stages), Ok(wanted), "{stages}");
        }
    }

    #[test]
    fn a_stage_at_the_start_which_asks_or_tells_what_is_hidden_is_refused() {
        for stages in [
            bson!([{ "$match": { "password": "x" } }]),
            bson!([{ "$sort": "-password" }]),
            bson!([{ "$sort": { "age": 1 } }, { "$group": { "_id": "$password" } }]),
            // The rows are found by it, before anything can be left out of them.
            bson!([{ "$match": { "$text": { "$search": "x" } } }]),
            bson!([{ "$match": { "$and": [{ "age": 5 }, { "$text": { "$search": "x" } }] } }]),
            bson!([{ "$geoNear": { "key": "place", "query": { "password": { "$regex": "^a" } } } }]),
            bson!([{ "$geoNear": { "key": "spot" } }]),
            bson!([{ "$search": { "compound": { "must": [{ "regex": { "path": "password", "query": "a.*" } }] } } }]),
            bson!([{ "$search": { "text": { "path": ["name", { "value": "password", "multi": "en" }], "query": "a" } } }]),
            bson!([{ "$search": { "text": { "path": { "wildcard": "*" }, "query": "a" } } }]),
            bson!([{ "$search": { "queryString": { "defaultPath": "name", "query": "password:a*" } } }]),
            bson!([{ "$search": { "moreLikeThis": { "like": { "password": "a" } } } }]),
            bson!([{ "$search": { "text": { "path": "name", "query": "a" }, "highlight": { "path": "password" } } }]),
            bson!([{ "$search": { "text": { "path": "name", "query": "a" }, "sort": { "password": 1 } } }]),
            bson!([{ "$search": { "somethingNew": { "query": "a" } } }]),
            bson!([{ "$searchMeta": { "facet": { "facets": { "f": { "type": "string", "path": "password" } } } } }]),
            bson!([{ "$vectorSearch": { "path": "password" } }]),
            bson!([{ "$vectorSearch": { "path": "name", "filter": { "password": "x" } } }]),
            bson!([{ "$vectorSearch": { "filter": { "age": 5 } } }]),
            bson!([{ "$rankFusion": { "input": { "pipelines": { "a": [{ "$match": { "password": "x" } }, { "$sort": { "age": 1 } }] } } } }]),
            bson!([{ "$scoreFusion": { "input": { "pipelines": { "a": [{ "$match": { "$expr": { "$eq": ["$$ROOT", 1] } } }] } } } }]),
            // What others ask for and write.
            bson!([{ "$planCacheStats": {} }]),
            bson!([{ "$changeStream": {} }]),
            bson!([{ "$currentOp": {} }]),
            // The key of an index holds every column of it.
            bson!([{ "$match": { "name": "a" } }, { "$project": { "k": { "$meta": "indexKey" } } }]),
            bson!([{ "$group": { "_id": { "$meta": "indexKey" } } }]),
        ] {
            assert!(place(&stages).is_err(), "{stages}");
        }
        assert!(place(&bson!([{ "$sort": { "age": 1 } }, { "$project": { "s": { "$meta": "sortKey" } } }])).is_ok());
    }

    #[test]
    fn rows_close_to_a_place_are_found_by_a_column_even_when_none_is_named() {
        let near = |key: Option<&str>| {
            let mut near = doc! { "near": [1, 2], "distanceField": "far" };
            near.extend(key.map(|key| ("key".to_owned(), Bson::from(key))));
            let mut named = Named::default();
            named.stage(&doc! { "$geoNear": near });
            named
        };
        assert_eq!(near(None), Named { unnamed_place: true, ..Named::default() });
        assert_eq!(near(Some("place")), Named { paths: vec!["place".to_owned()], ..Named::default() });
    }
}
