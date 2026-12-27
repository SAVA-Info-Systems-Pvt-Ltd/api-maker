//! Queries on the columns of the tables a row refers to.
//!
//! `{ "customer_id.city_id.name": "Pune" }` asks for the orders of the customers of a city : `customer_id` of an
//! order refers to a customer, `city_id` of a customer to a city. Such a query is answered in steps. The parts
//! which belong to other tables are taken out of the query and noted as joins (`CreateFindJoinFromFind`). Then
//! the joins are run, the innermost first : each one asks the query API of its table for the ids of the rows
//! which match, and hands them to the join before it, until the query of the request itself gets
//! `{ "customer_id": { "$in": [...] } }` (`CrudHelperUtils.fillFindFromFindJoin`).

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use am_value::js::value::{is_empty, is_truthy, to_text};
use bson::{Bson, Document, doc};
use futures_util::StreamExt as _;
use futures_util::future::BoxFuture;

use super::context;
use super::deep::{self, Target};
use super::flat::{is_logical, is_operator};
use super::schema;
use crate::app::App;
use crate::consts::{header, status};
use crate::error::{Outcome, ResponseError, Thrown};
use crate::messages::message;
use crate::request::{AmData, Internals};

/// What became of the joins of a query.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Joined {
    /// The query has what the joins found.
    Filled,
    /// A branch of the query can match nothing : the query is not run, its answer is empty.
    MatchesNothing,
}

/// A part of the path of a column : the columns of one table on the way.
pub(super) struct Division {
    pub(super) schema: Arc<Document>,
    pub(super) instance_name: String,
    pub(super) path: String,
    /// The column of this table the rows before it refer to, when the schema of that reference names one.
    source_primary_key: Option<String>,
}

/// Takes what a query asks of other tables out of its `find`, and notes it in its `find_join`.
///
/// # Errors
///
/// Errors for the client : a column the schemas do not have, a virtual column.
pub fn create<'a>(app: &'a Arc<App>, am: &'a AmData, query: &'a mut Document) -> BoxFuture<'a, Outcome<()>> {
    Box::pin(async move {
        let Some(root) = am.schema.clone() else { return Ok(()) };
        if !query.get("find").is_some_and(is_truthy) {
            query.insert("find", Document::new());
        }
        if !query.get("find_join").is_some_and(is_truthy) {
            query.insert("find_join", Vec::<Bson>::new());
        }
        let mut joins: HashMap<String, usize> = HashMap::new();

        // A text is read letter by letter (`for … in` of a text) : its keys are the places of its letters, which
        // are no columns of a table which has no columns of such names.
        if let Some(Bson::String(text)) = query.get("find") {
            for place in 0..text.encode_utf16().count() {
                let key = place.to_string();
                divide(app, am, &[key.as_str()], Arc::clone(&root)).await?;
            }
            return Ok(());
        }

        let keys: Vec<String> =
            query.get_document("find").map(|find| find.keys().cloned().collect()).unwrap_or_default();
        for key in keys {
            let Some(value) = query.get_document("find").ok().and_then(|find| find.get(&key)).cloned() else {
                continue;
            };
            if is_logical(&key) {
                // Every query of the list gets joins of its own.
                let mut wrapped: Vec<Bson> = Vec::new();
                if let Bson::Array(queries) = value {
                    for one in queries {
                        if is_empty(&one) {
                            continue;
                        }
                        let mut inner = doc! { "find": one };
                        create(app, am, &mut inner).await?;
                        wrapped.push(Bson::Document(inner));
                    }
                }
                if let Ok(find) = query.get_document_mut("find") {
                    find.insert(key, wrapped);
                }
                continue;
            }

            let steps: Vec<&str> = key.split('.').collect();
            let divisions = divide(app, am, &steps, Arc::clone(&root)).await?;
            if divisions.len() < 2 {
                continue;
            }
            let last = divisions.len() - 1;
            let mut previous_path: Option<String> = None;
            for (index, division) in divisions.iter().enumerate() {
                let source = (index != last).then(|| division.path.clone());
                let map_key = map_key_of(division, previous_path.as_deref(), source.as_deref());
                let known = joins.get(&map_key).copied();
                if index == last {
                    // The join of the table before it may be there already, from another column of the query.
                    let same_target = known
                        .and_then(|at| join_mut(query, at))
                        .filter(|join| join.get_str("find_key_target").ok() == previous_path.as_deref());
                    if let Some(join) = same_target {
                        if let Ok(find) = join.get_document_mut("find") {
                            find.insert(division.path.clone(), value.clone());
                        }
                    } else {
                        add(query, &mut joins, map_key, division, Some(value.clone()), previous_path.as_deref(), None);
                    }
                } else if known.is_none() {
                    add(query, &mut joins, map_key, division, None, previous_path.as_deref(), source.as_deref());
                }
                previous_path = Some(division.path.clone());
            }
            if let Ok(find) = query.get_document_mut("find") {
                find.remove(&key);
            }
        }
        Ok(())
    })
}

/// The join at a position counted from the end of the list : new joins are put in front, so the positions from
/// the front change while the ones from the end stay.
fn join_mut(query: &mut Document, from_end: usize) -> Option<&mut Document> {
    let joins = query.get_array_mut("find_join").ok()?;
    let at = joins.len().checked_sub(from_end + 1)?;
    joins.get_mut(at)?.as_document_mut()
}

fn map_key_of(division: &Division, target: Option<&str>, source: Option<&str>) -> String {
    let name = |field: &str| division.schema.get_str(field).unwrap_or_default();
    format!(
        "{}.{}.{}.{}.{}",
        division.instance_name,
        name("databaseName"),
        name("collectionName"),
        target.filter(|target| !target.is_empty()).unwrap_or("target"),
        source.filter(|source| !source.is_empty()).unwrap_or("source"),
    )
}

/// Puts a join in front of the joins of a query (`unshiftInJoinArr`).
fn add(
    query: &mut Document,
    joins: &mut HashMap<String, usize>,
    map_key: String,
    division: &Division,
    value: Option<Bson>,
    target: Option<&str>,
    source: Option<&str>,
) {
    let mut find = Document::new();
    if source.is_none_or(str::is_empty) {
        find.insert(division.path.clone(), value.unwrap_or(Bson::Null));
    }
    let text = |value: Option<&str>| value.map_or(Bson::Undefined, |value| Bson::String(value.to_owned()));
    let name = |field: &str| division.schema.get(field).cloned().unwrap_or(Bson::Undefined);
    let join = doc! {
        "find": find,
        "t_instance": &division.instance_name,
        "t_db": name("databaseName"),
        "t_col": name("collectionName"),
        "find_key_target": text(target),
        // The join the query itself is in names none : `null`, as the Node.js backend writes it.
        "find_id_source": source.map_or(Bson::Null, |source| Bson::String(source.to_owned())),
        "sourceTablePrimaryKey": text(division.source_primary_key.as_deref()),
    };
    let Ok(list) = query.get_array_mut("find_join") else { return };
    list.insert(0, Bson::Document(join));
    joins.insert(map_key, list.len() - 1);
}

/// The tables the path of a column goes through, with the columns of each (`getSuccessfulSchemaPath`).
pub(super) async fn divide(app: &App, am: &AmData, keys: &[&str], root: Arc<Document>) -> Outcome<Vec<Division>> {
    let mut divisions = Vec::new();
    let mut table = root;
    let mut keys: Vec<&str> = keys.to_vec();
    let mut source_primary_key: Option<String> = None;

    loop {
        // As far as the columns of this table go.
        let Own { mut found, property, last_column } = match own_steps(table.get("properties"), &keys) {
            Ok(own) => own,
            Err(key) => {
                // A virtual column is no column of the table : it can not be searched.
                let text = message("AM_00118", &[("field", &Bson::String(key.to_owned()))]);
                return Err(Thrown::Errors(vec![doc! {
                    "message": text, "field": key, "code": status::BAD_REQUEST, "type": "virtualFieldUsedInFind",
                }]));
            }
        };

        let instance = instance_of(app, am, table.get_str("instanceName").unwrap_or_default()).await?;
        let instance_name = instance.get_str("name").unwrap_or_default().to_owned();
        let name = |field: &str| table.get(field).cloned().unwrap_or(Bson::Undefined);
        // What is inside a column of free data (`meta.color`) belongs to it : the schema says nothing of it.
        if found.len() < keys.len() && property.as_ref().is_some_and(schema::is_json) {
            if instance.get_str("type").ok() != Some("MONGO_DB") {
                let column = found.join(".");
                return Err(Thrown::Errors(vec![doc! {
                    "message": format!("'{column}' holds free data : a request can not ask for what is in it on this database."),
                    "field": keys.join("."), "code": status::BAD_REQUEST, "type": "freeDataUsedInFind",
                }]));
            }
            found.clone_from(&keys);
        }
        if found.is_empty() {
            let field = keys.join(".");
            if !is_operator(&field) {
                let text = message(
                    "AM_00066",
                    &[
                        ("field", &Bson::String(field.clone())),
                        ("instanceName", &Bson::String(instance_name.clone())),
                        ("databaseName", &name("databaseName")),
                        ("collectionName", &name("collectionName")),
                    ],
                );
                return Err(Thrown::Errors(vec![doc! {
                    "message": text, "field": field, "code": status::BAD_REQUEST, "type": "schemaKeyNotFound",
                }]));
            }
        }
        let path = found.join(".");
        let rest: Vec<&str> = keys[found.len()..].to_vec();
        let last_found = last_column;
        divisions.push(Division {
            schema: Arc::clone(&table),
            instance_name: instance_name.clone(),
            path,
            source_primary_key: source_primary_key.take(),
        });
        let Some(last_found) = last_found else { return Ok(divisions) };
        if rest.is_empty() {
            return Ok(divisions);
        }

        // What is left belongs to the table the last column refers to.
        let of_column = |name: &str| -> Option<String> {
            let Some(Bson::Document(column)) = &property else { return None };
            column.get(name).filter(|value| is_truthy(value)).map(to_text)
        };
        let next_instance = of_column("instance").unwrap_or_else(|| instance_name.clone());
        // A path goes on in the tables of the instance of the request only.
        if let Some(refused) = super::deep::other_instance(am.common.base_param("instanceName"), &next_instance) {
            return Err(Thrown::Errors(vec![refused]));
        }
        let next_database = of_column("database").unwrap_or_else(|| to_text(&name("databaseName")));
        let next_table =
            of_column("collection").or_else(|| of_column("table")).unwrap_or_else(|| last_found.to_owned());
        let next = resolve_schema(app, am, &next_table, Some(&next_instance), Some(&next_database)).await?;
        let Some(next) = next else {
            // `colors.2` : the position of an item of a list is no column of another table.
            let position = am_value::js::number::string_to_number(rest[0]);
            if rest.len() == 1 && position >= 0.0 {
                return Ok(divisions);
            }
            let text = message(
                "AM_00063",
                &[
                    ("field", &Bson::String(keys.join("."))),
                    ("instanceName", &Bson::String(next_instance)),
                    ("databaseName", &Bson::String(next_database)),
                    ("collectionName", &name("collectionName")),
                ],
            );
            return Err(Thrown::Errors(vec![doc! { "message": text, "code": status::BAD_REQUEST }]));
        };
        source_primary_key = of_column("column");
        table = next;
        keys = rest;
    }
}

/// The steps of a path which are columns of one table.
struct Own<'k> {
    /// The steps, as far as the columns of the table go.
    found: Vec<&'k str>,
    /// What the schema says about the last of them.
    property: Option<Bson>,
    /// The last step which names a column : the one before it when the last one is the position of an item.
    last_column: Option<&'k str>,
}

/// How far the columns of a table go along a path. A step which is the position of an item of a list
/// (`orders.0.qty`, `scores.2`) is a step of the row : the schema has none for it, and what it says about the
/// items of the list goes on after it.
///
/// # Errors
///
/// The step which names a virtual column.
fn own_steps<'k>(properties: Option<&Bson>, keys: &[&'k str]) -> Result<Own<'k>, &'k str> {
    let mut own = Own { found: Vec::new(), property: None, last_column: None };
    let mut in_list = false;
    for key in keys {
        let below = own.property.as_ref().or(properties).and_then(|node| step_of(node, key));
        let Some((below, of_items)) = below.filter(|(below, _)| is_truthy(below)) else {
            if in_list && !key.is_empty() && key.bytes().all(|byte| byte.is_ascii_digit()) {
                in_list = false;
                own.found.push(key);
                continue;
            }
            break;
        };
        if matches!(below, Bson::Document(column) if column.get("isVirtualField").is_some_and(is_truthy)) {
            return Err(key);
        }
        let below = below.clone();
        own.property = Some(below);
        own.last_column = Some(key);
        own.found.push(key);
        in_list = of_items;
    }
    Ok(own)
}

/// What a part of a schema says about one step of a path, and whether it says it of the items of a list
/// ([`schema::value_at`] for one step).
fn step_of<'s>(node: &'s Bson, key: &str) -> Option<(&'s Bson, bool)> {
    let Bson::Document(object) = node else { return None };
    match am_value::js::value::get_in(object, key)? {
        Bson::Array(of_items) => Some((of_items.first()?, true)),
        other => Some((other, false)),
    }
}

/// The active instance of the account with a name (`getInstanceByNameFunRef`).
async fn instance_of(app: &App, am: &AmData, name: &str) -> Outcome<Arc<Document>> {
    let found = match am.common.user_id() {
        Some(user_id) => context::instance_by_name(app, name, user_id).await?,
        None => None,
    };
    found.ok_or_else(|| Thrown::exception("Cannot read properties of null (reading 'name')"))
}

/// The schema of a table named by a reference (`CrudHelperUtils.schemaResolver`) : in the instance and the
/// database of the schema of the request, unless the reference names others.
///
/// # Errors
///
/// An error for the client when the instance of the reference does not exist.
pub async fn resolve_schema(
    app: &App,
    am: &AmData,
    table: &str,
    instance_name: Option<&str>,
    database: Option<&str>,
) -> Outcome<Option<Arc<Document>>> {
    let Some(root) = am.schema.as_deref() else { return Ok(None) };
    let root_instance = root.get_str("instanceName").unwrap_or_default();
    let root_database = root.get_str("databaseName").unwrap_or_default();
    let wanted_instance = instance_name.filter(|name| !name.is_empty()).unwrap_or(root_instance);
    let wanted_database = database.filter(|name| !name.is_empty()).unwrap_or(root_database);

    let found = context::schema(app, am.common.api_path(), wanted_instance, wanted_database, table).await;
    if let Ok(Some(schema)) = found {
        return Ok(Some(schema));
    }
    // No such table : the name can be the primary key of the table of the request itself (`_id.salary`).
    let primary_key = root.get_document("calculated").ok().and_then(|calculated| calculated.get_str("primaryKey").ok());
    if instance_name == Some(root_instance) && database == Some(root_database) && Some(table) == primary_key {
        return Ok(am.schema.clone());
    }
    found.map(|_| None)
}

/// Runs the joins of a query and puts what they found into its `find` (`fillFindFromFindJoin`).
///
/// # Errors
///
/// Errors for the client, and what the query APIs of the joined tables answer.
pub fn fill<'a>(
    app: &'a Arc<App>,
    am: &'a AmData,
    headers: &'a Document,
    query: &'a mut Document,
    deep_errors: &'a mut Vec<ResponseError>,
) -> BoxFuture<'a, Outcome<Joined>> {
    Box::pin(async move {
        if !query.get("find").is_some_and(is_truthy) {
            query.insert("find", Document::new());
        }
        let mut matches_nothing = false;

        let joins: Vec<Bson> = match query.get("find_join") {
            Some(Bson::Array(joins)) => joins.clone(),
            _ => Vec::new(),
        };
        // The joins which ask their table by their own query only are asked together, before their turn.
        let mut asked_ahead = innermost_ids(app, am, headers, &joins).await;
        let mut found: HashMap<String, Vec<Bson>> = HashMap::new();
        // The lists which the next join of their chain has read already.
        let mut consumed: HashSet<String> = HashSet::new();
        for (index, join) in joins.into_iter().enumerate() {
            let mut join = match join {
                Bson::Document(join) => join,
                _ => Document::new(),
            };
            if !join.get("t_col").is_some_and(is_truthy) {
                return Err(Thrown::bad_request(message("AM_00036", &[])));
            }
            let target = deep::target_of(app, am, &mut join, deep_errors).await?;
            if !deep_errors.is_empty() {
                return Err(Thrown::Errors(deep_errors.clone()));
            }
            let Some(target) = target else { continue };

            let key_target = join.get("find_key_target").filter(|key| is_truthy(key)).map(to_text);
            let id_source = join.get("find_id_source").filter(|key| is_truthy(key)).map(to_text);
            if let Some(key_target) = &key_target {
                let ids = match asked_ahead.remove(&index) {
                    Some(ids) => ids?,
                    None => ids_of(app, am, headers, &target, &join, &found, &mut consumed).await?,
                };
                // Two chains of one query can end in the same column, like `customer_id.status` and
                // `customer_id.city_id.name` : a row has to match both, so only the ids of both stay. A list
                // which was read by the next join of its own chain belongs to a chain which is done.
                let ids = match found.get(key_target) {
                    Some(previous) if !consumed.contains(key_target) => intersect(previous, ids),
                    _ => ids,
                };
                found.insert(key_target.clone(), ids);
                consumed.remove(key_target);
            } else if let Some(id_source) = id_source {
                let ids = found.get(&id_source).cloned().unwrap_or_default();
                if let Ok(find) = query.get_document_mut("find") {
                    find.insert(id_source.clone(), doc! { "$in": ids });
                }
                consumed.insert(id_source);
            } else if let Ok(find) = query.get_document_mut("find") {
                // A join which names neither : JavaScript files it under `undefined`.
                find.insert("undefined", doc! { "$in": found.get("undefined").cloned().unwrap_or_default() });
                consumed.insert("undefined".to_owned());
            }
        }

        // The queries of `$and`, `$or` and `$nor` have joins of their own. Each one is worked on in its place.
        //
        // A query which can match nothing leaves nothing of an `$and`. Of an `$or` it is one way less to match
        // (nothing is left when every one of them is), and of a `$nor` it is one query less to keep rows out. What is
        // left is a query again in every case, and one which says the same : where nothing can match, the conditions
        // which say so stay in it.
        let keys: Vec<String> =
            query.get_document("find").map(|find| find.keys().cloned().collect()).unwrap_or_default();
        for key in keys.into_iter().filter(|key| is_logical(key)) {
            let count = match query.get_document("find").ok().and_then(|find| find.get(&key)) {
                Some(Bson::Array(queries)) => queries.len(),
                _ => 0,
            };
            let mut filled: Vec<Bson> = Vec::with_capacity(count);
            let all = key == "$and";
            // The queries which can match nothing.
            let mut never: Vec<Bson> = Vec::new();
            for index in 0..count {
                let Some(one) = item_mut(query, &key, index).map(std::mem::take) else { continue };
                if is_empty(&one) {
                    put_back(query, &key, index, one);
                    continue;
                }
                let Bson::Document(mut inner) = one else {
                    filled.push(one.clone());
                    put_back(query, &key, index, one);
                    continue;
                };
                // Its joins, and the ones of the lists in it : it is a query again then, whatever it says.
                let mut joined = fill(app, am, headers, &mut inner, deep_errors).await;
                if matches!(joined, Ok(Joined::Filled)) {
                    match inner.get("find") {
                        Some(find) if !is_empty(find) => match is_valid(find) {
                            Ok(true) => filled.push(find.clone()),
                            Ok(false) => joined = Ok(Joined::MatchesNothing),
                            Err(thrown) => joined = Err(thrown),
                        },
                        // (One which says nothing : `{}`.)
                        Some(nothing) => filled.push(nothing.clone()),
                        None => filled.push(Bson::Document(inner.clone())),
                    }
                }
                let asked = inner.get("find").cloned();
                put_back(query, &key, index, Bson::Document(inner));
                if joined? == Joined::MatchesNothing {
                    never.extend(asked);
                }
            }
            let Ok(find) = query.get_document_mut("find") else { continue };
            // (An empty query is a way to match for every row, for MongoDB : an SQL database is not asked it.)
            let is_a_way = |one: &Bson| am.is_documents() || !super::flat::says_nothing(one);
            if key == "$nor" {
                // One which can match nothing keeps no row out. It stays in the list : a list of such ones alone is true of
                // every row, which is another thing than a list of nothing.
                filled.append(&mut never);
            } else if !never.is_empty() && (all || !filled.iter().any(is_a_way)) {
                // Nothing is left of an `$and` with one of them, and no way to match of an `$or` which has no other.
                matches_nothing = true;
                filled.append(&mut never);
            }
            find.insert(key, filled);
        }

        Ok(if matches_nothing { Joined::MatchesNothing } else { Joined::Filled })
    })
}

/// The ids of the joins of a query which ask their table by their own query only : the innermost join of each chain,
/// whose ids no other join hands it. Nothing they ask depends on another join, so they are asked for together, a few
/// at a time ([`deep::QUERIES_AT_ONCE`]) : a query on the columns of two tables waits for the slower of their queries,
/// not for both. What each one finds, an error too, is taken at its turn : the joins before it are done first, and a
/// join which ends the query ends it there, as when they were asked one after the other. A join whose table is not
/// found is left to its turn, with its error. One such join alone is asked at its turn.
async fn innermost_ids(
    app: &Arc<App>,
    am: &AmData,
    headers: &Document,
    joins: &[Bson],
) -> HashMap<usize, Outcome<Vec<Bson>>> {
    let mut innermost = Vec::new();
    for (index, join) in joins.iter().enumerate() {
        let Some(join) = join.as_document() else { continue };
        let named = |key: &str| join.get(key).is_some_and(is_truthy);
        if !named("t_col") || !named("find_key_target") || named("find_id_source") {
            continue;
        }
        let mut join = join.clone();
        let mut errors = Vec::new();
        let Ok(Some(target)) = deep::target_of(app, am, &mut join, &mut errors).await else { continue };
        if errors.is_empty() {
            innermost.push((index, join, target));
        }
    }
    if innermost.len() < 2 {
        return HashMap::new();
    }
    futures_util::stream::iter(innermost.into_iter().map(|(index, join, target)| async move {
        // Such a join reads no list another join found.
        let ids = ids_of(app, am, headers, &target, &join, &HashMap::new(), &mut HashSet::new()).await;
        (index, ids)
    }))
    .buffered(deep::QUERIES_AT_ONCE)
    .collect()
    .await
}

/// The query at a position of the list of `$and` or `$or`.
fn item_mut<'a>(query: &'a mut Document, key: &str, index: usize) -> Option<&'a mut Bson> {
    match query.get_document_mut("find").ok()?.get_mut(key)? {
        Bson::Array(queries) => queries.get_mut(index),
        _ => None,
    }
}

fn put_back(query: &mut Document, key: &str, index: usize, value: Bson) {
    if let Some(place) = item_mut(query, key, index) {
        *place = value;
    }
}

/// The ids present in both lists, compared as texts : a number and its text are the same id.
fn intersect(previous: &[Bson], current: Vec<Bson>) -> Vec<Bson> {
    let keep: HashSet<String> = previous.iter().map(to_text).collect();
    current.into_iter().filter(|id| keep.contains(&to_text(id))).collect()
}

/// The ids of the rows of a joined table which match the query of the join (`getIdArrayFromFindQuery`).
async fn ids_of(
    app: &Arc<App>,
    am: &AmData,
    headers: &Document,
    target: &Target,
    join: &Document,
    found: &HashMap<String, Vec<Bson>>,
    consumed: &mut HashSet<String>,
) -> Outcome<Vec<Bson>> {
    if target.schema.is_none() && !am.is_documents() {
        return Err(deep::no_schema(target));
    }
    // The column the rows before refer to, when their schema names one, else the primary key of this table.
    let primary_key = join
        .get("sourceTablePrimaryKey")
        .filter(|key| is_truthy(key))
        .map(to_text)
        .or_else(|| target.schema.as_deref().and_then(schema::primary_key));
    let Some(primary_key) = primary_key else { return Err(deep::no_target_key(am, target)) };

    let mut find = match join.get("find") {
        Some(Bson::Document(find)) => find.clone(),
        _ => Document::new(),
    };
    if let Some(id_source) = join.get("find_id_source").filter(|key| is_truthy(key)).map(to_text) {
        find.insert(id_source.clone(), doc! { "$in": found.get(&id_source).cloned().unwrap_or_default() });
        consumed.insert(id_source);
    }
    let body = doc! { "find": find, "select": &primary_key };

    // The answer is read by the names of its columns : it must not be shaped the way the caller asked for its own.
    let mut headers = headers.clone();
    for name in
        [header::GET_ENCRYPTED_DATA, header::ENCRYPTED_PAYLOAD, header::RESPONSE_CASE, header::RESPONSE_OBJECT_TYPE]
    {
        headers.insert(name, Bson::Undefined);
    }
    let with_schema = target.schema.is_some();
    // Which rows are found goes by this table too.
    let internals = am.common.within(crate::cache::rows_for(&am.common, Internals::default()));
    let rows = deep::query(app, headers, body, target, with_schema, internals).await?;

    let mut ids = Vec::with_capacity(rows.len());
    for row in &rows {
        // The column is read by its name, as it is : the id of MongoDB as its text.
        match row.as_document().and_then(|row| row.get(&primary_key)) {
            // A row without a value in the column refers to no row, and no row refers to it : `null` among the
            // ids would match every row which has no value there.
            None | Some(Bson::Undefined | Bson::Null) => {}
            Some(Bson::ObjectId(id)) => ids.push(Bson::String(id.to_hex())),
            Some(value) => ids.push(value.clone()),
        }
    }
    Ok(ids)
}

/// Whether a query can match something (`IsQueryValidSilent`) : `$in` of an empty list can not. `$nin` of one
/// matches every row, as MongoDB has it : a value is none of no values.
///
/// # Errors
///
/// Errors for the client : `$in` without a list, `$gt` and its kind with something which has no order.
pub fn is_valid(find: &Bson) -> Outcome<bool> {
    let entries: Vec<(String, &Bson)> = match find {
        Bson::Document(object) => object.iter().map(|(key, value)| (key.clone(), value)).collect(),
        Bson::Array(items) => items.iter().enumerate().map(|(index, value)| (index.to_string(), value)).collect(),
        Bson::Null | Bson::Undefined => {
            return Err(Thrown::exception("Cannot convert undefined or null to object"));
        }
        _ => Vec::new(),
    };
    for (key, value) in entries {
        if is_operator(&key) {
            match key.as_str() {
                "$in" | "$nin" => match value {
                    Bson::Array(items) if items.is_empty() && key == "$in" => return Ok(false),
                    Bson::Array(_) => {}
                    _ => {
                        return Err(Thrown::Errors(vec![doc! {
                            "message": message("AM_00085", &[]), "code": status::BAD_REQUEST,
                        }]));
                    }
                },
                "$gt" | "$gte" | "$lt" | "$lte" => {
                    let ordered = matches!(value, Bson::String(_) | Bson::DateTime(_))
                        || am_value::js::value::as_number(value).is_some();
                    if !ordered {
                        return Err(Thrown::Errors(vec![doc! {
                            "message": message("AM_00086", &[]), "code": status::BAD_REQUEST,
                        }]));
                    }
                }
                _ => {}
            }
        } else {
            match value {
                Bson::Array(items) => {
                    for item in items {
                        if !is_valid(item)? {
                            return Ok(false);
                        }
                    }
                }
                Bson::Document(_) if !is_valid(value)? => return Ok(false),
                _ => {}
            }
        }
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use bson::bson;

    use super::*;

    /// A request for a table of MongoDB with a schema, for what reads a request.
    fn am_data() -> AmData {
        AmData {
            common: crate::request::Common::of_account(Arc::new(Document::new())),
            kind: crate::consts::InstanceApi { kind: crate::consts::InstanceApiKind::Query, schema: true },
            schema: None,
            instance: Arc::new(doc! { "type": "MONGO_DB" }),
            engine: Arc::new(crate::engine::mongo::MongoDb::default()),
            deep_errors: Vec::new(),
            to_caller: false,
            to_code: false,
            rendered: None,
            fills: crate::instance::fills::Fills::default(),
        }
    }

    /// A query of a list of `$and`, `$or` or `$nor` as [`create`] leaves it : with joins of its own, here none.
    fn one(find: Bson) -> Bson {
        bson!({ "find": find, "find_join": [] })
    }

    /// What [`fill`] makes of a `find` whose lists hold the queries of `items`, and what became of its joins.
    async fn filled(find: Document) -> (Joined, Document) {
        let (app, _root) = crate::testing::app().await;
        let am = am_data();
        let mut query = doc! { "find": find, "find_join": [] };
        let joined = fill(&app, &am, &Document::new(), &mut query, &mut Vec::new()).await.expect("no error");
        (joined, query.get_document("find").cloned().expect("a find"))
    }

    #[test]
    fn a_value_is_one_of_no_values_never_and_none_of_no_values_always() {
        let valid = |find: Bson| is_valid(&find).expect("no error");
        assert!(valid(bson!({ "a": { "$in": [1] } })));
        assert!(!valid(bson!({ "a": { "$in": [] } })));
        assert!(!valid(bson!({ "a": 1, "b": { "$gt": 2, "$in": [] } })));
        // As MongoDB has it : every row is none of no values.
        assert!(valid(bson!({ "a": { "$nin": [] } })));
        assert!(valid(bson!({ "a": { "$nin": [1] } })));
        // What `$not` negates is another matter : a row which is not one of none.
        assert!(valid(bson!({ "a": { "$not": { "$in": [] } } })));
        assert!(is_valid(&bson!({ "a": { "$in": 5 } })).is_err());
        assert!(is_valid(&bson!({ "a": { "$nin": "x" } })).is_err());
        assert!(is_valid(&bson!({ "a": { "$gt": true } })).is_err());
    }

    #[tokio::test]
    async fn a_query_which_matches_nothing_means_another_thing_in_each_list() {
        let nothing = || one(bson!({ "a": { "$in": [] } }));
        let some = || one(bson!({ "b": 1 }));

        // Nothing is left of an `$and`.
        let (joined, find) = filled(doc! { "$and": [nothing(), some()] }).await;
        assert_eq!(joined, Joined::MatchesNothing);
        // (The query still says so : what it is counted with, and what the logs show.)
        assert_eq!(find, doc! { "$and": [{ "b": 1 }, { "a": { "$in": [] } }] });

        // Of an `$or` it is one way less to match : the others stay.
        let (joined, find) = filled(doc! { "$or": [nothing(), some()], "c": 2 }).await;
        assert_eq!((joined, find), (Joined::Filled, doc! { "$or": [{ "b": 1 }], "c": 2 }));
        let (joined, find) = filled(doc! { "$or": [some(), nothing(), one(bson!({ "d": 3 }))] }).await;
        assert_eq!((joined, find), (Joined::Filled, doc! { "$or": [{ "b": 1 }, { "d": 3 }] }));
        // No way to match is left when every one of them is gone.
        let (joined, find) = filled(doc! { "$or": [nothing(), nothing()] }).await;
        assert_eq!(joined, Joined::MatchesNothing);
        assert_eq!(find, doc! { "$or": [{ "a": { "$in": [] } }, { "a": { "$in": [] } }] });

        // Of a `$nor` it is one which keeps no row out. It stays in the list : `$nor` of such ones alone is true of every row, and
        // so it is inside another list, where nothing would be left out (`{ "$nor": [{}, { "$nor": [nothing] }] }`).
        let never = || bson!({ "a": { "$in": [] } });
        let (joined, find) = filled(doc! { "$nor": [nothing(), some()], "c": 2 }).await;
        assert_eq!((joined, find), (Joined::Filled, doc! { "$nor": [{ "b": 1 }, never()], "c": 2 }));
        let (joined, find) = filled(doc! { "$nor": [nothing()], "c": 2 }).await;
        assert_eq!((joined, find), (Joined::Filled, doc! { "$nor": [never()], "c": 2 }));
        let (joined, find) = filled(doc! { "$nor": [one(bson!({})), one(bson!({ "$nor": [nothing()] }))] }).await;
        assert_eq!((joined, find), (Joined::Filled, doc! { "$nor": [{}, { "$nor": [never()] }] }));

        // A list inside a list : what is left of the inner one decides for the outer one.
        let (joined, find) = filled(doc! { "$or": [one(bson!({ "$and": [nothing(), some()] })), some()] }).await;
        assert_eq!((joined, find), (Joined::Filled, doc! { "$or": [{ "b": 1 }] }));
        let (joined, find) = filled(doc! { "$and": [one(bson!({ "$or": [nothing()] })), some()] }).await;
        assert_eq!(joined, Joined::MatchesNothing);
        // Every query of the list is a query again, the ones after it too.
        assert_eq!(find, doc! { "$and": [{ "b": 1 }, { "$or": [{ "a": { "$in": [] } }] }] });
        // (The query says itself that it can match nothing, before its lists do.)
        let by_itself = one(bson!({ "a": { "$in": [] }, "$or": [some(), some()] }));
        let (joined, find) = filled(doc! { "$and": [by_itself] }).await;
        assert_eq!(joined, Joined::MatchesNothing);
        assert_eq!(find, doc! { "$and": [{ "a": { "$in": [] }, "$or": [{ "b": 1 }, { "b": 1 }] }] });
        let two = one(bson!({ "$nor": [some()], "$or": [one(bson!({ "a": { "$in": [] } }))] }));
        let (joined, find) = filled(doc! { "$and": [two, one(bson!({ "$or": [some()] }))] }).await;
        assert_eq!(joined, Joined::MatchesNothing);
        assert_eq!(
            find,
            doc! { "$and": [{ "$or": [{ "b": 1 }] }, { "$nor": [{ "b": 1 }], "$or": [{ "a": { "$in": [] } }] }] }
        );
        let (joined, find) = filled(doc! { "$and": [one(bson!({ "$nor": [nothing()] })), some()] }).await;
        assert_eq!(joined, Joined::Filled);
        assert_eq!(find.get_array("$and").expect("a list").last(), Some(&bson!({ "b": 1 })));
        let (joined, find) = filled(doc! { "$nor": [one(bson!({ "$or": [nothing()] })), some()] }).await;
        assert_eq!((joined, find), (Joined::Filled, doc! { "$nor": [{ "b": 1 }, { "$or": [never()] }] }));

        // `$nin` of no values keeps every row : the query stays.
        let (joined, find) = filled(doc! { "$or": [one(bson!({ "a": { "$nin": [] } })), some()] }).await;
        assert_eq!((joined, find), (Joined::Filled, doc! { "$or": [{ "a": { "$nin": [] } }, { "b": 1 }] }));
        // Queries which can all match are left as they are.
        let (joined, find) =
            filled(doc! { "$nor": [some()], "$or": [some(), one(bson!({ "d": 3 }))], "$and": [some()] }).await;
        assert_eq!(joined, Joined::Filled);
        assert_eq!(find, doc! { "$nor": [{ "b": 1 }], "$or": [{ "b": 1 }, { "d": 3 }], "$and": [{ "b": 1 }] });
    }

    #[test]
    fn the_position_of_an_item_of_a_list_is_a_step_of_the_row() {
        let properties = bson!({
            "customer_id": { "__type": "number", "collection": "customers" },
            "scores": ["number"],
            "orders": [{ "qty": "number", "product_id": { "__type": "number", "collection": "products" } }],
            "total": { "__type": "number", "isVirtualField": true },
        });
        let own = |path: &'static str| {
            let keys: Vec<&str> = path.split('.').collect();
            own_steps(Some(&properties), &keys).map(|own| (own.found.join("."), own.last_column))
        };
        assert_eq!(own("customer_id"), Ok(("customer_id".to_owned(), Some("customer_id"))));
        assert_eq!(own("orders.qty"), Ok(("orders.qty".to_owned(), Some("qty"))));
        // The position of an item, and the column of the items after it.
        assert_eq!(own("scores.0"), Ok(("scores.0".to_owned(), Some("scores"))));
        assert_eq!(own("orders.0.qty"), Ok(("orders.0.qty".to_owned(), Some("qty"))));
        assert_eq!(own("orders.12"), Ok(("orders.12".to_owned(), Some("orders"))));
        // What follows a column which refers to another table is left for that table.
        assert_eq!(own("customer_id.name"), Ok(("customer_id".to_owned(), Some("customer_id"))));
        assert_eq!(own("orders.0.product_id.name"), Ok(("orders.0.product_id".to_owned(), Some("product_id"))));
        // A position is one of a list only, and one position.
        assert_eq!(own("customer_id.0"), Ok(("customer_id".to_owned(), Some("customer_id"))));
        assert_eq!(own("scores.0.1"), Ok(("scores.0".to_owned(), Some("scores"))));
        assert_eq!(own("orders.x.qty"), Ok(("orders".to_owned(), Some("orders"))));
        assert_eq!(own("nope.0"), Ok((String::new(), None)));
        assert_eq!(own("total"), Err("total"));
        let property_of = |path: &'static str| {
            let keys: Vec<&str> = path.split('.').collect();
            own_steps(Some(&properties), &keys).ok().and_then(|own| own.property)
        };
        assert_eq!(property_of("orders.0.qty"), Some(bson!("number")));
        assert_eq!(property_of("scores.3"), Some(bson!("number")));
        assert_eq!(property_of("orders.0.product_id"), Some(bson!({ "__type": "number", "collection": "products" })));
    }

    #[test]
    fn ids_of_two_chains_are_the_ones_of_both() {
        let previous = vec![bson!(1), bson!("2"), bson!(3)];
        assert_eq!(intersect(&previous, vec![bson!("1"), bson!(2), bson!(4)]), [bson!("1"), bson!(2)]);
        assert!(intersect(&[], vec![bson!(1)]).is_empty());
        assert!(intersect(&previous, Vec::new()).is_empty());
    }

    #[test]
    fn a_join_goes_in_front_and_is_found_again_from_the_end() {
        let customers = Arc::new(doc! { "databaseName": "main", "collectionName": "customers" });
        let cities = Arc::new(doc! { "databaseName": "main", "collectionName": "cities" });
        let division = |schema: &Arc<Document>, path: &str, key: Option<&str>| Division {
            schema: Arc::clone(schema),
            instance_name: "shop".to_owned(),
            path: path.to_owned(),
            source_primary_key: key.map(str::to_owned),
        };
        let mut query = doc! { "find": {}, "find_join": [] };
        let mut joins = HashMap::new();

        // `customer_id.city_id.name` : the orders by their customers, the customers by their cities.
        let first = division(&customers, "city_id", None);
        let first_key = map_key_of(&first, None, Some("city_id"));
        assert_eq!(first_key, "shop.main.customers.target.city_id");
        add(&mut query, &mut joins, first_key.clone(), &first, None, None, Some("city_id"));
        let last = division(&cities, "name", Some("code"));
        let last_key = map_key_of(&last, Some("city_id"), None);
        assert_eq!(last_key, "shop.main.cities.city_id.source");
        add(&mut query, &mut joins, last_key.clone(), &last, Some(bson!("Pune")), Some("city_id"), None);

        let list = query.get_array("find_join").expect("the joins");
        let join = |at: usize| list[at].as_document().expect("a join");
        // The join of the innermost table is in front : it runs first.
        assert_eq!(join(0).get_document("find").ok(), Some(&doc! { "name": "Pune" }));
        assert_eq!(join(0).get_str("t_col").ok(), Some("cities"));
        assert_eq!(join(0).get_str("find_key_target").ok(), Some("city_id"));
        assert_eq!(join(0).get("find_id_source"), Some(&Bson::Null));
        assert_eq!(join(0).get_str("sourceTablePrimaryKey").ok(), Some("code"));
        // The one before it hands the ids on : it asks nothing of its own.
        assert_eq!(join(1).get_document("find").ok(), Some(&Document::new()));
        assert_eq!(join(1).get_str("find_id_source").ok(), Some("city_id"));
        assert_eq!(join(1).get("find_key_target"), Some(&Bson::Undefined));
        assert_eq!(join(1).get("sourceTablePrimaryKey"), Some(&Bson::Undefined));
        assert_eq!(join(1).get_str("t_instance").ok(), Some("shop"));

        // Positions counted from the end stay when joins are put in front.
        assert_eq!(
            join_mut(&mut query, joins[&first_key]).and_then(|join| join.get_str("t_col").ok()),
            Some("customers")
        );
        assert_eq!(join_mut(&mut query, joins[&last_key]).and_then(|join| join.get_str("t_col").ok()), Some("cities"));
        assert!(join_mut(&mut query, 2).is_none());
        assert_eq!(map_key_of(&first, Some(""), Some("")), "shop.main.customers.target.source");
    }

    #[test]
    fn what_can_match_and_what_has_no_order_is_said_of_every_operator() {
        let valid = |find: Bson| is_valid(&find);
        // What has an order : texts, dates, numbers.
        for value in [bson!("b"), bson!(3), bson!(2.5), Bson::DateTime(bson::DateTime::from_millis(0))] {
            assert!(valid(bson!({ "a": { "$gte": value.clone(), "$lt": value } })).expect("no error"));
        }
        for value in [Bson::Null, bson!([1]), bson!({ "x": 1 })] {
            assert!(valid(bson!({ "a": { "$lte": value } })).is_err());
        }
        // A list of queries, and queries in a list of a column.
        assert!(!valid(bson!([{ "a": 1 }, { "b": { "$in": [] } }])).expect("no error"));
        assert!(!valid(bson!({ "a": [{ "b": { "$in": [] } }] })).expect("no error"));
        assert!(valid(bson!({ "a": [1, "x", { "b": 2 }] })).expect("no error"));
        // Nothing to look at : what JavaScript says of the keys of nothing.
        let Err(Thrown::Exception(nothing)) = valid(Bson::Null) else { panic!("null is refused") };
        assert_eq!(nothing.message, "Cannot convert undefined or null to object");
        assert!(valid(bson!(5)).expect("no error"));
    }

    #[tokio::test]
    async fn a_join_which_names_no_table_is_an_error_for_the_client() {
        let (app, _root) = crate::testing::app().await;
        let am = am_data();
        let mut query = doc! { "find_join": [{ "find": { "name": "x" }, "find_key_target": "customer_id" }] };
        let Err(Thrown::Errors(errors)) = fill(&app, &am, &Document::new(), &mut query, &mut Vec::new()).await else {
            panic!("refused")
        };
        assert_eq!(errors[0].get_i32("code").ok(), Some(400));
        // A query without a `find` gets one.
        assert_eq!(query.get_document("find").ok(), Some(&Document::new()));
    }

    #[tokio::test]
    async fn a_join_whose_table_names_no_column_for_the_ids_is_an_error_for_the_client() {
        let (app, _root) = crate::testing::app().await;
        let am = am_data();
        let mut query = doc! {
            "find": {},
            "find_join": [{ "find": { "name": "x" }, "t_col": "customers", "find_key_target": "customer_id" }],
        };
        let Err(Thrown::Errors(errors)) = fill(&app, &am, &Document::new(), &mut query, &mut Vec::new()).await else {
            panic!("refused")
        };
        let said = errors[0].get_str("message").unwrap_or_default();
        assert!(said.contains("customers"), "{said}");
    }

    #[tokio::test]
    async fn the_innermost_joins_of_a_query_are_asked_for_together_and_taken_at_their_turn() {
        let (app, _root) = crate::testing::app().await;
        let am = am_data();
        // Their tables name no column for the ids : each one fails, before any query, and its error waits.
        let innermost =
            |table: &str, target: &str| bson!({ "find": { "name": "x" }, "t_col": table, "find_key_target": target });
        let joins = vec![
            innermost("customers", "customer_id"),
            bson!({ "find": {}, "t_col": "cities", "find_key_target": "customer_id", "find_id_source": "city_id" }),
            innermost("products", "product_id"),
            bson!({ "find": {}, "find_key_target": "x" }),
        ];
        let ahead = innermost_ids(&app, &am, &Document::new(), &joins).await;
        let mut asked: Vec<usize> = ahead.keys().copied().collect();
        asked.sort_unstable();
        assert_eq!(asked, [0, 2], "the joins which ask by their own query, with a table");
        let said = |index: usize| match &ahead[&index] {
            Err(Thrown::Errors(errors)) => errors[0].get_str("message").unwrap_or_default().to_owned(),
            other => panic!("an error : {other:?}"),
        };
        assert!(said(0).contains("customers") && said(2).contains("products"));
        // One alone is asked for at its turn.
        assert!(innermost_ids(&app, &am, &Document::new(), &joins[..2]).await.is_empty());

        // The query ends at the first join, with its own error.
        let mut query = doc! { "find": {}, "find_join": joins };
        let Err(Thrown::Errors(errors)) = fill(&app, &am, &Document::new(), &mut query, &mut Vec::new()).await else {
            panic!("refused")
        };
        let first = errors[0].get_str("message").unwrap_or_default();
        assert!(first.contains("customers"), "{first}");
    }

    #[tokio::test]
    async fn the_ids_of_a_join_go_to_the_column_of_the_query_which_refers_to_them() {
        let (app, _root) = crate::testing::app().await;
        let am = am_data();
        // A join which hands ids on, and no join before it found any : the query matches none.
        let mut query = doc! {
            "find": { "status": "open" },
            "find_join": [{ "find": {}, "t_col": "customers", "find_id_source": "customer_id" }],
        };
        let joined = fill(&app, &am, &Document::new(), &mut query, &mut Vec::new()).await.expect("no error");
        assert_eq!(joined, Joined::Filled);
        assert_eq!(query.get_document("find").ok(), Some(&doc! { "status": "open", "customer_id": { "$in": [] } }));
        // A join which names neither column : JavaScript files it under `undefined`.
        let mut query = doc! { "find": {}, "find_join": [{ "find": {}, "t_col": "customers" }] };
        fill(&app, &am, &Document::new(), &mut query, &mut Vec::new()).await.expect("no error");
        assert_eq!(query.get_document("find").ok(), Some(&doc! { "undefined": { "$in": [] } }));
    }
}
