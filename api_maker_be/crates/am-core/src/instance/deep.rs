//! Rows in the place of the ids which refer to them (`deep`).
//!
//! `deep: ["customer_id"]` asks for the customer of each order instead of its id. The table a column refers to is
//! named by the schema, or by the item of `deep` itself (`t_col`, `t_key`). For every item the ids are collected
//! from the rows, the query API of the table they refer to is asked for those rows once, and each row is put
//! where its id was. An item can have a `deep` of its own, which is filled the same way in the rows just put in
//! place (`CrudHelperUtils.getDeep`).
//!
//! The table an item refers to is in the instance of the request : another database of the same instance may be
//! named, another instance may not ([`other_instance`]). Joins and virtual fields find their tables here too.

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::Arc;

use am_value::js::value::{as_number, get_path, is_truthy, to_text};
use bson::{Bson, Document, doc};
use futures_util::StreamExt as _;
use futures_util::future::BoxFuture;

use super::context;
use super::fills::{Fills, How};
use super::join::resolve_schema;
use super::path::{self, Targets};
use super::schema;
use super::to_schema;
use crate::app::App;
use crate::consts::{InstanceApi, InstanceApiKind, header, path as api_path, status, text};
use crate::engine::Family;
use crate::error::{Outcome, ResponseError, Thrown};
use crate::messages::message;
use crate::request::{AmData, ApiRequest, Internals};
use crate::validation;

/// The table an item of `deep`, or a join, refers to.
#[derive(Debug, Clone)]
pub struct Target {
    /// The path of the account.
    pub api_path: String,
    /// The instance, the database as the caller names it, and the table.
    pub instance: String,
    #[allow(missing_docs, reason = "see instance")]
    pub database: String,
    #[allow(missing_docs, reason = "see instance")]
    pub collection: String,
    /// The column of the table the ids are values of, when the schema of the reference names it.
    pub column: Option<String>,
    /// The schema of the table, for a request below `/api/schema`.
    pub schema: Option<Arc<Document>>,
    /// What the schema says about the column which refers to the table.
    pub property: Option<Bson>,
    /// The schema of the table that column is in, when it is known : the table of the request, or the one a path of
    /// references leads to. A virtual field which names no column of it to link by links by its primary key.
    pub source: Option<Arc<Document>>,
}

/// A value of an item, when it says something.
fn named(item: &Document, key: &str) -> Option<String> {
    item.get(key).filter(|value| is_truthy(value)).map(to_text)
}

/// The table an item refers to (`getSchemaForDeep`). An item which names no table, and whose column refers to
/// none, or which names a table of another instance, is an error for the client : it goes to `errors`, and there is
/// no target.
///
/// # Errors
///
/// An error for the client when the instance the item names does not exist.
pub async fn target_of(
    app: &App,
    am: &AmData,
    item: &mut Document,
    errors: &mut Vec<ResponseError>,
) -> Outcome<Option<Target>> {
    let api_path = am.common.base_param("apiPath").to_owned();
    let mut instance = named(item, "t_instance");
    let mut database = named(item, "t_db");
    let mut collection = named(item, "t_col");
    let mut column = named(item, "t_key");

    // What the item does not say, the schema says : the column it names refers to a table.
    if (instance.is_none() || database.is_none() || collection.is_none() || column.is_none())
        && let Some(root) = am.schema.as_deref()
    {
        let mut properties: Option<Bson> = root.get("properties").cloned();
        let source_key = named(item, "s_key").unwrap_or_default();
        let mut steps: Vec<&str> = if source_key.is_empty() { Vec::new() } else { source_key.split('.').collect() };
        steps.reverse();
        while let Some(step) = steps.pop() {
            properties = properties.as_ref().and_then(|properties| schema::value_at(properties, step)).cloned();
            item.insert("propertiesObj", properties.clone().unwrap_or(Bson::Undefined));
            let Some(Bson::Document(property)) = &properties else { continue };
            let refers_to = named(property, "collection").or_else(|| named(property, "table"));
            if !property.get("__type").is_some_and(is_truthy) {
                continue;
            }
            let Some(refers_to) = refers_to else { continue };
            if steps.is_empty() {
                // What the item says itself counts first.
                collection = collection.or(Some(refers_to));
                instance = instance.or_else(|| named(property, "instance"));
                database = database.or_else(|| named(property, "database"));
                column = column.or_else(|| named(property, "column"));
            } else {
                // The path goes on in the table the column refers to.
                let next = context::schema(
                    app,
                    &api_path,
                    instance.as_deref().unwrap_or_else(|| am.common.base_param("instanceName")),
                    database.as_deref().unwrap_or_else(|| am.common.base_param("dbEnvironment")),
                    collection.as_deref().unwrap_or(&refers_to),
                )
                .await?;
                if let Some(next) = next {
                    properties = next.get("properties").cloned();
                }
            }
        }
    }
    let instance = instance.unwrap_or_else(|| am.common.base_param("instanceName").to_owned());
    let database = database.unwrap_or_else(|| am.common.base_param("dbEnvironment").to_owned());
    if let Some(refused) = other_instance(am.common.base_param("instanceName"), &instance) {
        errors.push(refused);
        return Ok(None);
    }

    let Some(collection) = collection else {
        let field = item.get("s_key").cloned().unwrap_or(Bson::Undefined);
        errors.push(doc! {
            "message": message("AM_00037", &[("field", &field)]), "code": status::BAD_REQUEST,
        });
        return Ok(None);
    };
    // Only a request with a schema reads the rows it refers to by their schema.
    let schema = if am.schema.is_some() {
        context::schema(app, &api_path, &instance, &database, &collection).await?
    } else {
        None
    };
    let property = item.get("propertiesObj").filter(|property| !matches!(property, Bson::Undefined)).cloned();
    Ok(Some(Target { api_path, instance, database, collection, column, schema, property, source: None }))
}

/// The error for the client when an item names a table of `named`, an instance other than the one of the request
/// (`own`) : rows are put in place from the instance of the request only. `None` for the same instance, and for a
/// request which names no instance.
pub fn other_instance(own: &str, named: &str) -> Option<ResponseError> {
    if own.is_empty() || own == named {
        return None;
    }
    Some(doc! {
        "message": format!(
            "The table of another instance can not be read here : deep, joins and virtual fields read the tables of \
             the instance [{own}] only, not of [{named}]."
        ),
        "code": status::BAD_REQUEST,
        "type": "otherInstance",
        "field": named,
    })
}

/// `AM_00039` : a table of an SQL database is read by its schema only.
pub fn no_schema(target: &Target) -> Thrown {
    Thrown::bad_request(message(
        "AM_00039",
        &[
            ("instanceName", &Bson::String(target.instance.clone())),
            ("databaseName", &Bson::String(target.database.clone())),
            ("collectionName", &Bson::String(target.collection.clone())),
        ],
    ))
}

/// `AM_00040` : nothing says which column of the table the ids are values of.
pub fn no_target_key(am: &AmData, target: &Target) -> Thrown {
    let of_request = am.schema.as_deref().and_then(|schema| schema.get("collectionName")).cloned();
    Thrown::bad_request(message(
        "AM_00040",
        &[
            ("collectionName", &Bson::String(target.collection.clone())),
            ("collectionNameTarget", &of_request.unwrap_or(Bson::Undefined)),
        ],
    ))
}

/// Asks the query API of a table for rows, inside the process (`hitQueryAPIAndGetData`). The call is a request
/// of its own : who may read the table is checked for it like for any other.
///
/// # Errors
///
/// The errors the API answers.
pub async fn query(
    app: &Arc<App>,
    headers: Document,
    body: Document,
    target: &Target,
    with_schema: bool,
    internals: Internals,
) -> Outcome<Vec<Bson>> {
    let asked = Asked { headers, body, with_schema, internals };
    query_table(app, &target.table(), asked).await
}

/// A table of an account, by its names.
#[derive(Debug, Clone, Copy)]
pub struct Table<'a> {
    /// The path of the account.
    pub api_path: &'a str,
    /// The instance, the database as callers name it, and the table.
    pub instance: &'a str,
    #[allow(missing_docs, reason = "see instance")]
    pub database: &'a str,
    #[allow(missing_docs, reason = "see instance")]
    pub collection: &'a str,
}

/// What the query API of a table is asked, inside the process.
#[derive(Debug)]
pub struct Asked {
    /// The headers of the call.
    pub headers: Document,
    /// Its body : `find`, `select`, `sort`, ...
    pub body: Document,
    /// Whether the table is read by its schema.
    pub with_schema: bool,
    /// What API Maker knows about the call.
    pub internals: Internals,
}

/// [`query`] for a table which is named.
///
/// # Errors
///
/// The errors the API answers.
pub async fn query_table(app: &Arc<App>, table: &Table<'_>, asked: Asked) -> Outcome<Vec<Bson>> {
    let Asked { mut headers, body, with_schema, internals } = asked;
    // A request of its own : it is no step of a cycle of the one it is made for.
    let request_id = uuid::Uuid::new_v4().to_string();
    headers.insert(header::REQUEST_ID, request_id.clone());

    let instance_name = table.instance;
    let base = if with_schema { api_path::SCHEMA } else { api_path::GEN };
    let url = format!("{base}/{}/{instance_name}/{}/{}/query", table.api_path, table.database, table.collection);
    let params = doc! {
        "apiPath": table.api_path,
        "instanceName": instance_name,
        "database": table.database,
        "collection": table.collection,
    };
    let request = ApiRequest {
        method: "POST".to_owned(),
        url,
        headers,
        params,
        query: Bson::Undefined,
        body: Bson::Document(body),
        internals,
        request_id,
        request_time: 0,
        remote_ip: "127.0.0.1".to_owned(),
        there: None,
        files: None,
        secure: false,
    };
    let kind = InstanceApi { kind: InstanceApiKind::Query, schema: with_schema };
    let mut envelope = super::call(app, request, kind).await?;

    if let Some(Bson::Array(errors)) = envelope.get("errors")
        && !errors.is_empty()
    {
        return Err(Thrown::Errors(errors.iter().filter_map(|error| error.as_document().cloned()).collect()));
    }
    match envelope.remove("data") {
        Some(Bson::Array(rows)) => Ok(rows),
        _ => Ok(Vec::new()),
    }
}

/// Fills the references `deep` names in `data`, a row or a list of rows (`getDeep`). Errors of the items go to
/// `errors`.
///
/// # Errors
///
/// Errors for the client, and what the query APIs of the tables referred to answer.
pub async fn populate(
    app: &Arc<App>,
    am: &AmData,
    headers: &Document,
    deep: &mut Bson,
    data: &mut Bson,
    errors: &mut Vec<ResponseError>,
    fills: &mut Fills,
) -> Outcome<()> {
    populate_remembering(app, am, headers, deep, data, errors, fills, None).await
}

/// [`populate`] for one bunch of rows of a request whose rows arrive a bunch at a time : the rows its references
/// read are [`Remembered`] from bunch to bunch, and asked of their tables once.
///
/// # Errors
///
/// See [`populate`].
#[expect(clippy::too_many_arguments, reason = "populate, and what it remembers")]
pub async fn populate_remembering(
    app: &Arc<App>,
    am: &AmData,
    headers: &Document,
    deep: &mut Bson,
    data: &mut Bson,
    errors: &mut Vec<ResponseError>,
    fills: &mut Fills,
    remembered: Option<&mut Remembered>,
) -> Outcome<()> {
    let mut parts = [Part { initial_key: None, deep: std::mem::replace(deep, Bson::Null) }];
    note_selected_through(app, am, &mut parts[0].deep).await;
    let filled = level(app, am, headers, &mut parts, data, errors, fills, remembered).await;
    let [part] = parts;
    *deep = part.deep;
    filled
}

/// Notes in the items of the first level of `deep` which select some columns of their rows what the items after them
/// read through them (`selectFromNextDeep`, [`select_for_deep`]) : `customer_id.city_id` after a `customer_id` which
/// selects `name` reads `city_id` of the customers, which is selected with `name`. The items below are noted when the rows
/// of the item they are below are asked for, and the first level when what the query itself selects is worked out : but
/// a query which selects nothing of its own does not work it out, and the column was left out. Nothing is said of what
/// can not be noted : the turn of the item says what is wrong with it.
async fn note_selected_through(app: &App, am: &AmData, deep: &mut Bson) {
    let Bson::Array(items) = deep else { return };
    let key_of = |item: &Bson| match item {
        Bson::String(name) => Some(name.clone()),
        Bson::Document(item) => item.get("s_key").filter(|key| is_truthy(key)).map(to_text),
        _ => None,
    };
    let needed = items.iter().enumerate().any(|(index, item)| {
        let (Bson::Document(object), Some(key)) = (item, key_of(item)) else { return false };
        let below = format!("{key}.");
        object.get("select").is_some_and(is_truthy)
            && items[index + 1..].iter().any(|next| key_of(next).is_some_and(|next| next.starts_with(&below)))
    });
    if !needed {
        return;
    }
    let mut query = doc! { "deep": std::mem::take(items) };
    let _noted = select_for_deep(app, am, am.schema.as_deref(), &mut query, &mut Document::new()).await;
    if let Some(Bson::Array(noted)) = query.remove("deep") {
        *items = noted;
    }
}

/// The most rows [`Remembered`] keeps for a request : rows past them are asked for again when they come again.
const REMEMBERED_ROWS: usize = 100_000;

/// The rows the references of a request read, kept while it is answered a bunch of rows at a time (`deep` of rows as
/// they arrive) : the bunches refer to the same rows again and again, a thousand rows of events to a few customers. A
/// bunch asks a table only for the ids no bunch before asked for, and the rows of the table are the ones they were
/// when they were first read : one state of each, for the whole answer. The hooks of the query of a table run for the
/// ids it is asked for, which are fewer. A virtual field is asked for every bunch : it reads the rows which refer to
/// the rows of the bunch, which are new.
#[derive(Debug, Default)]
pub struct Remembered {
    /// By what an item asks (its table, the column of its ids, its query), the rows found for each id : none, for an
    /// id which found none.
    asked: HashMap<String, HashMap<String, Vec<Bson>>>,
    /// How many rows are kept.
    rows: usize,
}

/// How many queries the items of one level of `deep`, or the parts of the rows of a virtual field, have running at the
/// same time (`deepQueriesAtOnce`).
pub(super) const QUERIES_AT_ONCE: usize = 4;

/// A list of items of `deep`, at a place of the rows : the `deep` of the request, or the one of an item, below it.
#[derive(Debug)]
struct Part {
    /// The path of the column of the item it is below, from the rows of the request.
    initial_key: Option<String>,
    /// The items, as the request names them : a list, or a text of names.
    deep: Bson,
}

/// One level of `deep` : the items of its parts, one part after the other, each item with the `deep` below it
/// (`getDeepOfLevel`). The level of the request has one part ; a level below has one per item of the level above
/// which has a `deep` of its own.
///
/// The items are done in their order : an item is checked, its rows are put in place, and the first item which fails
/// ends the level. The queries are asked sooner : the rows of the items which read other keys of the rows than the one
/// whose turn it is are asked for with its own, [`QUERIES_AT_ONCE`] at a time ([`ask_ahead`]), and those items are
/// filled with it. The `deep` below all of them is filled then, as one level : the references below two references
/// are asked for together too. A level of three references takes about as long as its slowest query, a `deep` of two
/// levels below two references as long as two queries, not four.
///
/// The errors the answer names are the ones of the items done one after the other, the `deep` below each one right
/// after it : a part which comes after errors is not begun (the next item would have ended the level). An answer which
/// failed may hold rows of more references.
#[expect(clippy::too_many_arguments, reason = "a level, where it is, what it found and filled, what it remembers")]
fn level<'a>(
    app: &'a Arc<App>,
    am: &'a AmData,
    headers: &'a Document,
    parts: &'a mut [Part],
    data: &'a mut Bson,
    errors: &'a mut Vec<ResponseError>,
    fills: &'a mut Fills,
    remembered: Option<&'a mut Remembered>,
) -> BoxFuture<'a, Outcome<()>> {
    Box::pin(async move {
        // Names given as a text are a list for this pass, and an item given as a name is an item for this
        // pass : what the request asked for stays as it was sent. An item which is an object is worked on
        // where it is (the table it refers to is noted in it), as the Node.js backend does. A part which is not
        // what it should be is said so when its turn comes.
        let checks: Vec<Option<Thrown>> = parts
            .iter()
            .map(|part| {
                let listed;
                let deep = match &part.deep {
                    Bson::String(names) => {
                        listed = Bson::Array(names_of(names));
                        &listed
                    }
                    deep => deep,
                };
                validation::validate("SysDeepItem", deep, true).map_err(Thrown::validation).err()
            })
            .collect();
        let mut items = Items::of(parts, checks);
        let filled = fill_level(app, am, headers, &mut items, data, errors, fills, remembered).await;
        items.put_back(parts);
        filled
    })
}

/// [`level`], once its items are taken out of their parts.
#[expect(clippy::too_many_arguments, reason = "see level")]
async fn fill_level(
    app: &Arc<App>,
    am: &AmData,
    headers: &Document,
    items: &mut Items,
    data: &mut Bson,
    errors: &mut Vec<ResponseError>,
    fills: &mut Fills,
    mut remembered: Option<&mut Remembered>,
) -> Outcome<()> {
    let mut index = 0;
    while index < items.len() {
        if !items.begin(items.part_of(index), errors)? {
            return Ok(());
        }
        // The table the item refers to : from the item itself, or from the schema. It may be known already.
        let ready = match items.readies[index].take() {
            Some(ready) => ready,
            None => {
                let initial_key = items.initial_key(index).map(str::to_owned);
                let Some(item) = items.item(index) else {
                    index += 1;
                    continue;
                };
                prepare(app, am, item, initial_key.as_deref()).await
            }
        };
        errors.extend(ready.reported);
        let target = ready.target?;
        if !errors.is_empty() {
            return Ok(());
        }
        let Some(target) = target else { return Ok(()) };
        ready.checked?;

        // The item, and the ones whose rows were asked for with its own : their rows are put in place, in their order.
        let filled: Vec<(usize, String, Target)> = if is_virtual(&target) {
            if let Some(item) = items.item(index) {
                populate_virtual(app, am, headers, item, &target, data, fills).await?;
            }
            vec![(index, ready.full_key, target)]
        } else {
            let current = Current { index, full_key: &ready.full_key, target: &target };
            let group = ask_ahead(app, am, headers, data, items, current, remembered.as_deref_mut()).await;
            for (member, full_key, target) in &group {
                // The others were made ready, and found clean, by `ask_ahead`.
                items.readies[*member] = None;
                let rows = items.fetched[*member].take().unwrap_or_else(|| Ok(Vec::new()))?;
                if let Some(item) = items.item(*member) {
                    fill_item(am, item, full_key, target, rows, data, fills)?;
                }
            }
            group
        };
        index = filled.last().map_or(index, |(last, _, _)| *last) + 1;

        // The `deep` below each of them, as one level.
        let mut below: Vec<(usize, Part)> = Vec::new();
        for (member, full_key, _) in &filled {
            let Some(slot) = items.item(*member).and_then(|item| item.get_mut("deep")).filter(|deep| is_truthy(deep))
            else {
                continue;
            };
            let deep = std::mem::replace(slot, Bson::Null);
            below.push((*member, Part { initial_key: Some(full_key.clone()), deep }));
        }
        if below.is_empty() {
            continue;
        }
        let (members, mut parts): (Vec<usize>, Vec<Part>) = below.into_iter().unzip();
        let nested = level(app, am, headers, &mut parts, data, errors, fills, remembered.as_deref_mut()).await;
        for (member, part) in members.into_iter().zip(parts) {
            if let Some(slot) = items.item(member).and_then(|item| item.get_mut("deep")) {
                *slot = part.deep;
            }
        }
        nested?;
        // Errors of the items below end the level too : at the next item, once the table it refers to
        // was looked up, as the Node.js backend has it.
    }
    // A part without items is checked all the same.
    items.begin(items.parts(), errors)?;
    Ok(())
}

/// An item of a level, taken out of its part.
#[derive(Debug)]
struct Entry {
    /// Which part it is of.
    part: usize,
    /// The item : an object of the list, or a name made an object for this pass. `None` for what is no item.
    item: Option<Document>,
    /// What goes back in its place in the list instead of the item : a name, or what is no item.
    instead: Option<Bson>,
}

/// The items of a level while it is filled.
struct Items {
    entries: Vec<Entry>,
    /// The path of the column each part is below.
    initial_keys: Vec<Option<String>>,
    /// The parts whose items were taken out of their list, which get them back.
    taken: Vec<bool>,
    /// What the check of each part found, until its turn.
    checks: Vec<Option<Thrown>>,
    /// The parts begun so far.
    begun: usize,
    /// Items made ready before their turn, by [`ask_ahead`].
    readies: Vec<Option<Ready>>,
    /// The rows of items asked for before their turn, by [`ask_ahead`].
    fetched: Vec<Option<Outcome<Vec<Bson>>>>,
}

impl Items {
    fn of(parts: &mut [Part], checks: Vec<Option<Thrown>>) -> Self {
        let mut entries = Vec::new();
        let mut taken = vec![false; parts.len()];
        for (index, part) in parts.iter_mut().enumerate() {
            match &mut part.deep {
                Bson::String(names) => entries.extend(names_of(names).into_iter().map(|name| Entry {
                    part: index,
                    item: Some(doc! { "s_key": name }),
                    instead: None,
                })),
                Bson::Array(list) => {
                    taken[index] = true;
                    entries.extend(std::mem::take(list).into_iter().map(|item| match item {
                        Bson::Document(item) => Entry { part: index, item: Some(item), instead: None },
                        Bson::String(source_key) => Entry {
                            part: index,
                            item: Some(doc! { "s_key": source_key.clone() }),
                            instead: Some(Bson::String(source_key)),
                        },
                        other => Entry { part: index, item: None, instead: Some(other) },
                    }));
                }
                _ => {}
            }
        }
        let count = entries.len();
        Self {
            entries,
            initial_keys: parts.iter().map(|part| part.initial_key.clone()).collect(),
            taken,
            checks,
            begun: 0,
            readies: std::iter::repeat_with(|| None).take(count).collect(),
            fetched: std::iter::repeat_with(|| None).take(count).collect(),
        }
    }

    /// Gives the parts their items back, in their order : the objects as the level left them.
    fn put_back(self, parts: &mut [Part]) {
        let mut lists: Vec<Vec<Bson>> = parts.iter().map(|_| Vec::new()).collect();
        for entry in self.entries {
            let item = match (entry.instead, entry.item) {
                (Some(instead), _) => instead,
                (None, Some(item)) => Bson::Document(item),
                (None, None) => continue,
            };
            lists[entry.part].push(item);
        }
        for ((part, list), taken) in parts.iter_mut().zip(lists).zip(self.taken) {
            if taken {
                part.deep = Bson::Array(list);
            }
        }
    }

    fn len(&self) -> usize {
        self.entries.len()
    }

    fn parts(&self) -> usize {
        self.initial_keys.len()
    }

    fn part_of(&self, index: usize) -> usize {
        self.entries[index].part
    }

    /// The path of the column the item is below.
    fn initial_key(&self, index: usize) -> Option<&str> {
        self.initial_keys.get(self.part_of(index)).and_then(Option::as_deref)
    }

    /// Whether a part was found to be what it should be.
    fn is_valid(&self, part: usize) -> bool {
        self.checks.get(part).is_some_and(Option::is_none)
    }

    /// Begins the parts up to `part`, the ones without items on the way : what the check of each found is thrown, and
    /// a part after errors is not begun (`false`) : the item it is below would not have been reached.
    fn begin(&mut self, part: usize, errors: &[ResponseError]) -> Outcome<bool> {
        while self.begun <= part && self.begun < self.checks.len() {
            if self.begun > 0 && !errors.is_empty() {
                return Ok(false);
            }
            if let Some(thrown) = self.checks[self.begun].take() {
                return Err(thrown);
            }
            self.begun += 1;
        }
        Ok(true)
    }

    /// The item at a place : `None` for what is neither a name nor an object, which is no item.
    fn item(&mut self, index: usize) -> Option<&mut Document> {
        self.entries.get_mut(index).and_then(|entry| entry.item.as_mut())
    }
}

/// An item made ready (`prepareDeepItem`) : the table it refers to, and what its checks found, which counts once the
/// items before it are done.
struct Ready {
    /// The path of its column from the rows of the request.
    full_key: String,
    /// The errors for the client its checks found : they end the level at this item.
    reported: Vec<ResponseError>,
    /// The table it refers to, or what was thrown on the way.
    target: Outcome<Option<Target>>,
    /// What the checks of that table threw, when there is one.
    checked: Outcome<()>,
}

/// Makes an item ready : the table it refers to is found from the item itself, or from the schema. Nothing of the rows
/// is read : an item can be made ready before the items in front of it are done.
async fn prepare(app: &App, am: &AmData, item: &mut Document, initial_key: Option<&str>) -> Ready {
    let source_key = item.get("s_key").map(to_text).unwrap_or_default();
    let full_key = match initial_key {
        Some(initial) if !initial.is_empty() => format!("{initial}.{source_key}"),
        _ => source_key,
    };
    let mut reported = Vec::new();
    let target: Outcome<Option<Target>> = async {
        // The table the column of the item is in : the one of the request, or the one its path leads to.
        let source = if full_key.contains('.') {
            fill_from_nested_schema(app, am, item, &full_key).await?
        } else {
            check_source_key(am, &full_key, &mut reported);
            am.schema.clone()
        };
        let target = target_of(app, am, item, &mut reported).await?;
        Ok(target.map(|target| Target { source, ..target }))
    }
    .await;
    let checked = match &target {
        Ok(Some(target)) => check_target(am, item, target),
        _ => Ok(()),
    };
    Ready { full_key, reported, target, checked }
}

/// A request below `/api/schema` reads the table of an item by its schema, and finds the column the item names there.
fn check_target(am: &AmData, item: &Document, target: &Target) -> Outcome<()> {
    if !is_schema_api(am) {
        return Ok(());
    }
    if target.schema.is_none() {
        return Err(Thrown::bad_request(message(
            "AM_00067",
            &[
                ("instanceName", &Bson::String(target.instance.clone())),
                ("databaseName", &Bson::String(target.database.clone())),
                ("collectionName", &Bson::String(target.collection.clone())),
            ],
        )));
    }
    if let Some(target_key) = named(item, "t_key") {
        let known = target
            .schema
            .as_deref()
            .and_then(|schema| schema.get("properties"))
            .and_then(|properties| schema::value_at(properties, &target_key))
            .is_some_and(is_truthy);
        if !known {
            return Err(key_not_found(&target_key, &target.instance, &target.database, &target.collection));
        }
    }
    Ok(())
}

/// Whether an item fills a virtual field : rows of another table which refer to the rows of the request.
fn is_virtual(target: &Target) -> bool {
    matches!(&target.property, Some(Bson::Document(property)) if property.get("isVirtualField").is_some_and(is_truthy))
}

/// The first key of the rows an item reads its ids at and fills, when its path is plain keys : two items with other
/// first keys read and fill other values of the rows, and so do the `deep` below them. `None` for an item which can
/// touch any value : a virtual field, a path with `$` or brackets (`isPlainDeepKey`).
fn first_key<'k>(source_key: &'k str, target: &Target) -> Option<&'k str> {
    let plain = !source_key.is_empty()
        && !source_key.contains(['$', '[', ']'])
        && source_key.split('.').all(|segment| !segment.is_empty());
    if !plain || is_virtual(target) {
        return None;
    }
    source_key.split('.').next()
}

/// The item whose turn it is, made ready.
#[derive(Clone, Copy)]
struct Current<'c> {
    index: usize,
    full_key: &'c str,
    target: &'c Target,
}

/// Asks for the rows of the item whose turn it is, and with them for the rows of the items after it which read other
/// keys of the rows : the values they read stay as they are until their turn. The items after it are made ready on the
/// way, in the parts after its own too (the `deep` below other items of the level above, which read other rows). It
/// stops at the first one which would end the level, which fills a virtual field, whose path is not plain, which reads
/// a key one of them reads in its part, or which is in a part which is not what it should be. Gives the items asked
/// for, with the path of their column and their table : they are filled together. What each one finds waits for its
/// turn, errors too.
async fn ask_ahead(
    app: &Arc<App>,
    am: &AmData,
    headers: &Document,
    data: &Bson,
    items: &mut Items,
    current: Current<'_>,
    mut remembered: Option<&mut Remembered>,
) -> Vec<(usize, String, Target)> {
    let mut group: Vec<(usize, String, Target)> =
        vec![(current.index, current.full_key.to_owned(), current.target.clone())];
    let source_key = |items: &mut Items, index: usize| {
        items.item(index).and_then(|item| item.get("s_key")).map(to_text).unwrap_or_default()
    };
    let own = source_key(items, current.index);
    if let Some(first) = first_key(&own, current.target) {
        // Two parts are below two items which read other keys : what one part reads, the other does not.
        let mut taken = vec![(items.part_of(current.index), first.to_owned())];
        for next in current.index + 1..items.len() {
            let part = items.part_of(next);
            if !items.is_valid(part) {
                break;
            }
            if items.readies[next].is_none() {
                let initial_key = items.initial_key(next).map(str::to_owned);
                let Some(item) = items.item(next) else { continue };
                items.readies[next] = Some(prepare(app, am, item, initial_key.as_deref()).await);
            }
            let Some(ready) = items.readies[next].as_ref() else { continue };
            let (true, Ok(Some(target)), Ok(())) = (ready.reported.is_empty(), &ready.target, &ready.checked) else {
                break;
            };
            let (full_key, target) = (ready.full_key.clone(), target.clone());
            let theirs = source_key(items, next);
            let Some(key) = first_key(&theirs, &target) else { break };
            if taken.iter().any(|(their_part, taken)| *their_part == part && taken == key) {
                break;
            }
            taken.push((part, key.to_owned()));
            group.push((next, full_key, target));
        }
    }

    // What each one asks for, in their order : an item learns on the way what it selects. The ids of an item are
    // asked for in parts of as many as its table takes in one query : one part, most of the time.
    let mut asked: Vec<(usize, Target, Outcome<Option<Asked>>)> = Vec::with_capacity(group.len());
    // What the items had read already, and what they now ask for, to be kept : by item.
    let mut remembering: HashMap<usize, Remembering> = HashMap::new();
    for (index, full_key, target) in &group {
        let (index, target) = (*index, target.clone());
        let ids: Vec<Bson> = path::values_at(data, full_key).into_iter().map(Cow::into_owned).collect();
        let item = items.item(index);
        let (false, Some(item)) = (ids.is_empty(), item) else {
            asked.push((index, target, Ok(None)));
            continue;
        };
        match asking_of(app, am, headers, item, &target, None).await {
            Ok(asking) => {
                let ids = match remembered.as_deref() {
                    Some(remembered) => {
                        let (ids, kept) = remembered.split(&target, &asking, ids);
                        remembering.insert(index, kept);
                        ids
                    }
                    None => ids,
                };
                if ids.is_empty() {
                    asked.push((index, target, Ok(None)));
                    continue;
                }
                for part in parts_of(ids, asking.at_once) {
                    asked.push((index, target.clone(), Ok(Some(asking.with(part)))));
                }
            }
            Err(thrown) => asked.push((index, target, Err(thrown))),
        }
    }
    let found: Vec<(usize, Outcome<Vec<Bson>>)> =
        futures_util::stream::iter(asked.into_iter().map(|(index, target, asked)| async move {
            let rows = match asked {
                Ok(Some(asked)) => query_table(app, &target.table(), asked).await,
                Ok(None) => Ok(Vec::new()),
                Err(thrown) => Err(thrown),
            };
            (index, rows)
        }))
        .buffered(QUERIES_AT_ONCE)
        .collect()
        .await;
    let found = gathered(found);
    for (index, mut rows) in found {
        if let (Some(remembered), Some(kept), Ok(rows)) =
            (remembered.as_deref_mut(), remembering.remove(&index), &mut rows)
        {
            remembered.keep(kept, rows);
        }
        items.fetched[index] = Some(rows);
    }
    group
}

/// What an item of a bunch takes of [`Remembered`] : the rows of the ids which were asked for before, and what the
/// ids it asks for now are to be kept under.
#[derive(Debug)]
struct Remembering {
    /// What the item asks, which its rows are kept under.
    asks: String,
    /// The column of the rows the ids are values of.
    column: String,
    /// The keys of the ids asked for now.
    asked: Vec<String>,
    /// The rows of the ids asked for before.
    known: Vec<Bson>,
}

impl Remembered {
    /// The ids an item has to ask for, the ones no bunch before asked for, and what it takes of what was asked.
    fn split(&self, target: &Target, asking: &Asking, ids: Vec<Bson>) -> (Vec<Bson>, Remembering) {
        let asks = format!(
            "{}\u{1}{}\u{1}{}\u{1}{}\u{1}{}",
            target.instance,
            target.database,
            target.collection,
            asking.column,
            am_value::json::document_to_string(&asking.body)
        );
        let of_item = self.asked.get(&asks);
        let (mut unknown, mut asked, mut known) = (Vec::new(), Vec::new(), Vec::new());
        for id in ids {
            let key = path::key_of(&id);
            match of_item.and_then(|rows| rows.get(&key)) {
                Some(rows) => known.extend(rows.iter().cloned()),
                None => {
                    asked.push(key);
                    unknown.push(id);
                }
            }
        }
        (unknown, Remembering { asks, column: asking.column.clone(), asked, known })
    }

    /// Keeps the rows an item found for the ids it asked for, and gives it the rows it had read before with them.
    fn keep(&mut self, kept: Remembering, rows: &mut Vec<Bson>) {
        let Remembering { asks, column, asked, known } = kept;
        if self.rows + rows.len() <= REMEMBERED_ROWS {
            let of_item = self.asked.entry(asks).or_default();
            for key in asked {
                of_item.entry(key).or_default();
            }
            for row in rows.iter() {
                of_item.entry(path::key_of_row(row, &column)).or_default().push(row.clone());
            }
            self.rows += rows.len();
        }
        rows.extend(known);
    }
}

/// `a, b ,` as `["a", "b"]` (`getDeepArrayFromString`).
fn names_of(names: &str) -> Vec<Bson> {
    names.split(',').map(str::trim).filter(|name| !name.is_empty()).map(|name| Bson::String(name.to_owned())).collect()
}

fn is_schema_api(am: &AmData) -> bool {
    am.common.api.schema_type == "SCHEMA"
}

fn key_not_found(field: &str, instance: &str, database: &str, collection: &str) -> Thrown {
    let text = message(
        "AM_00066",
        &[
            ("field", &Bson::String(field.to_owned())),
            ("instanceName", &Bson::String(instance.to_owned())),
            ("databaseName", &Bson::String(database.to_owned())),
            ("collectionName", &Bson::String(collection.to_owned())),
        ],
    );
    Thrown::Errors(vec![doc! {
        "code": status::BAD_REQUEST, "message": text, "field": field, "type": "schemaKeyNotFound",
    }])
}

/// The column an item names must be one of the schema of the request (`validateSourceKeyInDeep`).
fn check_source_key(am: &AmData, full_key: &str, errors: &mut Vec<ResponseError>) {
    if !is_schema_api(am) {
        return;
    }
    let schema = am.schema.as_deref();
    let known = schema
        .and_then(|schema| schema.get("properties"))
        .and_then(|properties| schema::value_at(properties, full_key))
        .is_some_and(is_truthy);
    if known {
        return;
    }
    let name = |field: &str| schema.and_then(|schema| schema.get(field)).cloned().unwrap_or(Bson::Undefined);
    let text = message(
        "AM_00066",
        &[
            ("field", &Bson::String(full_key.to_owned())),
            ("instanceName", &am.instance.get("name").cloned().unwrap_or(Bson::Undefined)),
            ("databaseName", &name("databaseName")),
            ("collectionName", &name("collectionName")),
        ],
    );
    errors.push(doc! {
        "code": status::BAD_REQUEST, "message": text, "field": full_key, "type": "schemaKeyNotFound",
    });
}

/// An item below another one : its path goes through the tables the items above it refer to. The table its own
/// column refers to is found by following the path through their schemas, and noted in the item
/// (`goToNestedSchemaAndFillIDCValuesInDeepItem`). Gives the schema of the table that column is in, when the table it
/// refers to was found.
async fn fill_from_nested_schema(
    app: &App,
    am: &AmData,
    item: &mut Document,
    full_key: &str,
) -> Outcome<Option<Arc<Document>>> {
    if named(item, "t_instance").is_some() && named(item, "t_db").is_some() && named(item, "t_col").is_some() {
        return Ok(None);
    }
    let steps: Vec<&str> = full_key.split('.').collect();
    let mut in_table: Vec<&str> = Vec::new();
    let mut so_far: Vec<&str> = Vec::new();
    let mut table: Option<Arc<Document>> = am.schema.clone();
    let mut last_successful_path = String::new();
    let mut holder: Option<Arc<Document>> = None;

    for (index, step) in steps.iter().enumerate() {
        let is_last = index == steps.len() - 1;
        in_table.push(step);
        so_far.push(step);
        let Some(current) = table.clone() else { continue };
        let property =
            current.get("properties").and_then(|properties| schema::value_at(properties, &in_table.join("."))).cloned();
        let Some(Bson::Document(property)) = property else { continue };
        if !property.get("__type").is_some_and(is_truthy) {
            continue;
        }
        // The column refers to a table : the path goes on there.
        in_table.clear();
        let of_table = |field: &str| current.get_str(field).unwrap_or_default().to_owned();
        let instance = match named(&property, "instance") {
            Some(instance) => instance,
            None => {
                let of_schema = match am.common.user_id() {
                    Some(user_id) => context::instance_by_name(app, &of_table("instanceName"), user_id).await?,
                    None => None,
                };
                let Some(of_schema) = of_schema else {
                    return Err(Thrown::exception("Cannot read properties of null (reading 'name')"));
                };
                of_schema.get_str("name").unwrap_or_default().to_owned()
            }
        };
        let database = named(&property, "database").unwrap_or_else(|| of_table("databaseName"));
        let collection = named(&property, "collection").or_else(|| named(&property, "table"));
        table = match &collection {
            Some(collection) => {
                context::schema(app, am.common.base_param("apiPath"), &instance, &database, collection).await?
            }
            None => {
                // The instance is looked up before the table is : one which does not exist is an error.
                context::schema(app, am.common.base_param("apiPath"), &instance, &database, "").await?
            }
        };
        let Some(target) = table.as_deref() else { continue };
        if is_last {
            let keep = |item: &mut Document, key: &str, value: Option<String>| {
                if named(item, key).is_none() {
                    item.insert(key, value.map_or(Bson::Undefined, Bson::String));
                }
            };
            keep(item, "t_instance", Some(instance));
            keep(item, "t_db", Some(database));
            keep(item, "t_col", collection);
            // The column of the target the ids are values of : the one the item names, else the one the schema
            // names, else the primary key of the target, as for an item of the first level. (The Node.js backend
            // takes the one the schema names over the item's, and else the primary key of the table the reference is
            // in, which is the key of another table.) That key stays the last resort, for a target without one.
            if named(item, "t_key").is_none() {
                let key = named(&property, "column").or_else(|| schema::primary_key(target)).or_else(|| {
                    current.get_document("calculated").ok().and_then(|calculated| named(calculated, "primaryKey"))
                });
                if let Some(key) = key {
                    item.insert("t_key", key);
                }
            }
            item.insert("propertiesObj", Bson::Document(property));
            item.insert("lastSuccessfulPath", last_successful_path.clone());
            holder = Some(Arc::clone(&current));
        } else {
            last_successful_path = so_far.join(".");
        }
    }
    Ok(holder)
}

/// Puts the rows an item refers to, as they were read, in their place (`populateDeepItem`).
fn fill_item(
    am: &AmData,
    item: &Document,
    full_key: &str,
    target: &Target,
    mut rows: Vec<Bson>,
    data: &mut Bson,
    fills: &mut Fills,
) -> Outcome<()> {
    // The rows of the other table reach the caller with the columns its groups let it read of that table.
    if am.common.api_access_type != crate::consts::AccessType::Public
        && super::columns::are_set(am.common.api_user.as_ref())
        && let Some(schema) = target.schema.as_deref()
    {
        let instance = schema.get_str("instanceName").unwrap_or(&target.instance);
        let mut found = Bson::Array(rows);
        super::columns::of_table(
            am.common.api_user.as_ref(),
            instance,
            schema,
            super::columns::Sending::User,
            &mut found,
        )?;
        rows = match found {
            Bson::Array(rows) => rows,
            _ => Vec::new(),
        };
    }

    let target_key = named(item, "t_key").unwrap_or_else(|| text::MONGO_ID.to_owned());
    let multiple = item.get("isMultiple").is_some_and(is_truthy);
    let targets = Targets::index(rows, &target_key, multiple);
    let count = |key: &str| item.get(key).and_then(as_number).filter(|number| !number.is_nan()).unwrap_or(0.0);
    let (skip, limit) = (count("skip"), count("limit"));
    path::fill(data, full_key, targets, skip, limit);
    let keys: Vec<&str> = full_key.split('.').collect();
    fills.note(&keys, How::of(multiple, skip, limit), None);
    Ok(())
}

/// How the rows of a virtual field are asked for : by the column of their table which refers to the rows of the
/// request, and one row of the request at a time or many.
#[derive(Debug, Clone, Copy)]
struct Linked<'a> {
    column: &'a str,
    one_by_one: bool,
}

/// Fills a virtual field (`implementDeepForVirtualField`) : a field which is in no row, and stands for the rows
/// of another table which refer to the row (the orders of a customer). The schema names the column of the row
/// which is referred to, and the column of the other table which refers to it ([`virtual_linkers`]).
async fn populate_virtual(
    app: &Arc<App>,
    am: &AmData,
    headers: &Document,
    item: &mut Document,
    target: &Target,
    data: &mut Bson,
    fills: &mut Fills,
) -> Outcome<()> {
    // A field nothing links is left as it is.
    let (Some(read_key), Some(linker)) = virtual_linkers(app, item, target).await else { return Ok(()) };

    // A field of a table which is itself referred to is filled in the rows of that table, inside the rows of
    // the request.
    let below = named(item, "lastSuccessfulPath");
    let full_key = match &below {
        Some(below) => format!("{below}.{read_key}"),
        None => read_key.clone(),
    };
    let source_key = named(item, "s_key").unwrap_or_default();
    let set_at = match &below {
        Some(below) => source_key.replacen(&format!("{below}."), "", 1),
        None => source_key,
    };
    let one_by_one = item.get_str("fetchingTechnique").ok() == Some("one_by_one");
    let asked = item.get_document("fetchingTechniqueSettings").ok().and_then(|settings| settings.get("chunkSize"));
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a positive number of rows")]
    let asked = asked.and_then(as_number).filter(|size| *size >= 1.0).map(|size| size as usize);
    let multiple = item.get("isMultiple").is_some_and(is_truthy);
    let count = |key: &str| item.get(key).and_then(as_number).filter(|number| !number.is_nan()).unwrap_or(0.0);
    let (skip, limit) = (count("skip"), count("limit"));

    // One row which was saved or changed is rows like any others.
    let rows: &mut [Bson] = match data {
        Bson::Array(rows) => rows.as_mut_slice(),
        Bson::Document(_) => std::slice::from_mut(data),
        _ => return Ok(()),
    };
    let below_keys: Vec<&str> = below.as_deref().map(|below| below.split('.').collect()).unwrap_or_default();
    let read_keys: Vec<&str> = read_key.split('.').collect();
    let set_keys: Vec<&str> = set_at.split('.').collect();
    let place: Vec<&str> = below_keys.iter().chain(&set_keys).copied().collect();
    let asking = if rows.is_empty() {
        None
    } else {
        Some(asking_of(app, am, headers, item, target, Some(Linked { column: &linker, one_by_one })).await?)
    };
    // How many rows of the request one query is for (`VirtualFieldUtils.CHUNK_SIZE`, a thousand in the Node.js
    // backend) : one at a time, the ones the item asks for, else as many as the table takes ids in one query.
    let at_once = asking.as_ref().map_or(crate::consts::DEEP_ROWS_AT_ONCE, |asking| asking.at_once);
    let chunk = if one_by_one { 1 } else { asked.map_or(at_once, |asked| asked.min(at_once)) }.max(1);
    fills.note(&place, How::of(multiple, skip, limit), Some(chunk));
    let Some(asking) = asking else { return Ok(()) };
    // The ids of every part, read before a part is filled : a part fills values of its own rows only. A query is made
    // for every part, one without ids too.
    let parts = parts_of_rows(rows, &full_key, chunk);
    let counts: Vec<usize> = parts.iter().map(|(count, _)| *count).collect();
    // The parts are asked for at the same time, a few at once, and filled in their order : a part which fails ends the
    // field there, the parts before it filled, as when they were asked for one after the other.
    let table = target.table();
    let mut answers =
        futures_util::stream::iter(parts.into_iter().map(|(_, ids)| query_table(app, &table, asking.with(ids))))
            .buffered(QUERIES_AT_ONCE);
    let mut rest = rows;
    for count in counts {
        let (chunk, after) = std::mem::take(&mut rest).split_at_mut(count);
        rest = after;
        let found = answers.next().await.unwrap_or_else(|| Ok(Vec::new()))?;
        let mut targets = Targets::index(found, &linker, multiple);
        let key_at = |object: &Document| path::key_of(&first_at(object, &read_keys).unwrap_or(Bson::Undefined));
        // The keys are read first unless rows are widely shared : the last object of a key takes its rows, the ones
        // before it a copy.
        let mut keys = Vec::new();
        let shared = targets.widely_shared(chunk.len());
        if !shared {
            for row in chunk.iter_mut() {
                objects_at(row, &below_keys, &mut |object| keys.push(key_at(object)));
            }
        }
        let mut keys = path::with_last_uses(keys);
        for row in chunk.iter_mut() {
            objects_at(row, &below_keys, &mut |object| {
                let found = if shared {
                    targets.take(&key_at(object), false, skip, limit)
                } else {
                    keys.next().and_then(|(key, last)| targets.take(&key, last, skip, limit))
                };
                // A row nothing refers to keeps the field as it is.
                if let Some(value) = found {
                    set_in(object, &set_keys, value);
                }
            });
        }
    }
    Ok(())
}

/// The columns a virtual field links its rows by : the column of the table of the field whose values the rows of the
/// other table hold (`s_columnVirtualLinker`), and the column of the other table which holds them
/// (`t_columnVirtualLinker`). What the item names counts first (`s_keyColumnVirtualLinker`, `t_keyColumnVirtualLinker`),
/// then what the schema says. Left out of both, they are the primary key of the table of the field, and the one column
/// of the other table which refers to that table ([`referring_column`]) : the rows of a customer are the orders whose
/// `customer_id` is its `_id`. What was found that way is noted in the item, as the table it refers to is : the next
/// bunch of rows of a stream reads it there. `None` for what can not be found : the field is not filled.
async fn virtual_linkers(app: &App, item: &mut Document, target: &Target) -> (Option<String>, Option<String>) {
    let of_schema = |key: &str| match &target.property {
        Some(Bson::Document(property)) => property.get(key).filter(|value| is_truthy(value)).map(to_text),
        _ => None,
    };
    let mut read_key = named(item, "s_keyColumnVirtualLinker").or_else(|| of_schema("s_columnVirtualLinker"));
    let mut linker = named(item, "t_keyColumnVirtualLinker").or_else(|| of_schema("t_columnVirtualLinker"));
    if read_key.is_none() {
        read_key = target.source.as_deref().and_then(schema::primary_key);
        if let Some(key) = &read_key {
            item.insert("s_keyColumnVirtualLinker", key.clone());
        }
    }
    if linker.is_none() {
        linker = referring_column(app, target).await;
        if let Some(column) = &linker {
            item.insert("t_keyColumnVirtualLinker", column.clone());
        }
    }
    (read_key, linker)
}

/// The column of the table of the rows of a virtual field which refers to the table the field is in, when it is the
/// only one (`t_columnVirtualLinker` may be left out then), see [`referring_column_of`].
async fn referring_column(app: &App, target: &Target) -> Option<String> {
    let (Some(source), Some(rows)) = (target.source.as_deref(), target.schema.as_deref()) else { return None };
    referring_column_of(app, &target.api_path, source, rows).await
}

/// The column of the table whose schema is `rows` which refers to the table whose schema is `source`, when it is the
/// only one : a column of the first level of `rows` whose `collection` or `table` is that table, in its instance and its
/// database. None, or two such columns, give `None` : which column links the rows is not known. A master save links
/// the rows of a virtual field by it too.
pub(super) async fn referring_column_of(
    app: &App,
    api_path: &str,
    source: &Document,
    rows: &Document,
) -> Option<String> {
    let properties = rows.get_document("properties").ok()?;
    let source_table = source.get_str("collectionName").ok()?;
    let of_rows = |field: &str| rows.get_str(field).unwrap_or_default().to_owned();
    let mut found: Option<String> = None;
    for (name, property) in properties {
        let Bson::Document(property) = property else { continue };
        if !property.get("__type").is_some_and(is_truthy) || property.get("isVirtualField").is_some_and(is_truthy) {
            continue;
        }
        let Some(table) = named(property, "collection").or_else(|| named(property, "table")) else { continue };
        // A name which can not be the one of the table is not looked up.
        if !plain_table(&table).eq_ignore_ascii_case(plain_table(source_table)) {
            continue;
        }
        let instance = named(property, "instance").unwrap_or_else(|| of_rows("instanceName"));
        let database = named(property, "database").unwrap_or_else(|| of_rows("databaseName"));
        let refers_to = context::schema(app, api_path, &instance, &database, &table).await;
        if !matches!(&refers_to, Ok(Some(refers_to)) if is_same_table(refers_to, source)) {
            continue;
        }
        if found.is_some() {
            return None;
        }
        found = Some(name.clone());
    }
    found
}

/// The name of a table without the schema of the database it is in (`dbo.orders` : `orders`).
fn plain_table(name: &str) -> &str {
    name.split_once('.').map_or(name, |(_, table)| table)
}

/// Whether two schemas are the schema of one table : the same document, or the same names.
fn is_same_table(first: &Document, second: &Document) -> bool {
    if let (Some(first), Some(second)) = (first.get("_id"), second.get("_id")) {
        return first == second;
    }
    let name = |schema: &Document, field: &str| schema.get_str(field).unwrap_or_default().to_owned();
    name(first, "instanceName") == name(second, "instanceName")
        && name(first, "databaseName").eq_ignore_ascii_case(&name(second, "databaseName"))
        && name(first, "collectionName") == name(second, "collectionName")
}

/// Calls `visit` for the objects a path leads to (`GetValueFromObject` with flat data) : through lists, and
/// through the lists a list holds.
pub(crate) fn objects_at(value: &mut Bson, keys: &[&str], visit: &mut dyn FnMut(&mut Document)) {
    match value {
        Bson::Array(items) => {
            for item in items {
                objects_at(item, keys, visit);
            }
        }
        Bson::Document(object) => match keys.split_first() {
            None => visit(object),
            Some((key, rest)) => {
                if let Some(next) = object.get_mut(*key) {
                    objects_at(next, rest, visit);
                }
            }
        },
        _ => {}
    }
}

/// The first value a path leads to in an object, lists flattened.
fn first_at(object: &Document, keys: &[&str]) -> Option<Bson> {
    fn first(value: &Bson, keys: &[&str]) -> Option<Bson> {
        match (value, keys.split_first()) {
            (Bson::Array(items), _) => items.iter().find_map(|item| first(item, keys)),
            (Bson::Undefined, _) => None,
            (value, None) => Some(value.clone()),
            (Bson::Document(object), Some((key, rest))) => object.get(*key).and_then(|next| first(next, rest)),
            _ => None,
        }
    }
    let (key, rest) = keys.split_first()?;
    object.get(*key).and_then(|value| first(value, rest))
}

/// Puts a value at a path of an object (`SetValueInObject`) : objects on the way are made when they are not
/// there, and a list on the way gets a copy of the value in each of its objects.
fn set_in(object: &mut Document, keys: &[&str], value: Bson) {
    let Some((key, rest)) = keys.split_first() else { return };
    if rest.is_empty() {
        object.insert(*key, value);
        return;
    }
    if !matches!(object.get(*key), Some(Bson::Document(_) | Bson::Array(_))) {
        object.insert(*key, Document::new());
    }
    match object.get_mut(*key) {
        Some(Bson::Document(next)) => set_in(next, rest, value),
        Some(Bson::Array(items)) => {
            for item in items {
                if let Bson::Document(next) = item {
                    set_in(next, rest, value.clone());
                }
            }
        }
        _ => {}
    }
}

/// The ids a path finds in the rows of a part of the rows of a request, each once.
/// The rows of a request in parts, one query of a virtual field each : `chunk` rows at most, fewer when their ids would
/// take more than [`ID_BYTES_AT_ONCE`]. How many rows each part has, and the ids a path finds in them, each once.
fn parts_of_rows(rows: &[Bson], full_key: &str, chunk: usize) -> Vec<(usize, Vec<Bson>)> {
    let chunk = chunk.max(1);
    let mut parts = Vec::new();
    let mut start = 0;
    while start < rows.len() {
        let (mut ids, mut seen, mut bytes) = (Vec::new(), std::collections::HashSet::new(), 0);
        let mut end = start;
        while end < rows.len() && end - start < chunk {
            let new: Vec<Bson> = path::values_at(&rows[end], full_key)
                .into_iter()
                .filter(|id| !seen.contains(&path::key_of(id)))
                .map(Cow::into_owned)
                .collect();
            let more: usize = new.iter().map(bytes_of).sum();
            // A row whose ids would not fit begins the next part, unless it is the first of its own.
            if end > start && bytes + more > ID_BYTES_AT_ONCE {
                break;
            }
            for id in new {
                if seen.insert(path::key_of(&id)) {
                    bytes += bytes_of(&id);
                    ids.push(id);
                }
            }
            end += 1;
        }
        parts.push((end - start, ids));
        start = end;
    }
    parts
}

/// How many bytes of ids one query of deep populate gives MongoDB at most : a command holds 16 MB at most, a million
/// ids of MongoDB take about 21 MB.
const ID_BYTES_AT_ONCE: usize = 8 * 1024 * 1024;

/// About the bytes an id takes in the list of a command of MongoDB : its type, its place in the list, its value.
fn bytes_of(id: &Bson) -> usize {
    let value = match id {
        Bson::String(text) | Bson::Symbol(text) => text.len() + 5,
        Bson::ObjectId(_) => 12,
        Bson::Int32(_) => 4,
        Bson::Boolean(_) => 1,
        Bson::Null | Bson::Undefined => 0,
        Bson::Decimal128(_) => 16,
        // A number of 64 bits, a date, and what else an id is.
        _ => 8,
    };
    value + 9
}

/// What the query API of the table an item refers to is asked for its rows, but the ids : the same for every query of
/// the item, made once.
#[derive(Debug)]
struct Asking {
    headers: Document,
    /// The body : its `find` holds what the item asks for.
    body: Document,
    /// The column of the `find` the ids go to.
    column: String,
    with_schema: bool,
    internals: Internals,
    /// How many ids one query gives the table ([`ids_at_once`]).
    at_once: usize,
}

impl Asking {
    /// What is asked for the rows of some ids. They go in the `find` after what the item asks for : the ids can not be
    /// replaced by a query of the caller.
    fn with(&self, ids: Vec<Bson>) -> Asked {
        let mut body = self.body.clone();
        if let Ok(find) = body.get_document_mut("find") {
            find.insert(self.column.clone(), doc! { "$in": ids });
        }
        Asked { headers: self.headers.clone(), body, with_schema: self.with_schema, internals: self.internals.clone() }
    }
}

impl Target {
    /// The table, by its names.
    fn table(&self) -> Table<'_> {
        Table {
            api_path: &self.api_path,
            instance: &self.instance,
            database: &self.database,
            collection: &self.collection,
        }
    }
}

/// How many ids one query of deep populate gives a table ([`crate::consts::DEEP_ROWS_AT_ONCE`]), by the name of the kind
/// of its database. Each id is a value of the statement of an SQL database, which takes 65,535 at most (PostgreSQL and
/// MySQL). Room is left for the values of the query of the item itself.
fn ids_at_once(kind: Option<&str>) -> usize {
    let most = match kind {
        Some("MYSQL_DB" | "MARIA_DB" | "POSTGRE_SQL_DB") => 60_000,
        _ => usize::MAX,
    };
    most.clamp(1, crate::consts::DEEP_ROWS_AT_ONCE)
}

/// Ids in parts of `at_once` at most, and of [`ID_BYTES_AT_ONCE`] at most, in their order : each part is asked for in a
/// query of its own. One part, most of the time.
fn parts_of(ids: Vec<Bson>, at_once: usize) -> Vec<Vec<Bson>> {
    let at_once = at_once.max(1);
    let bytes: usize = ids.iter().map(bytes_of).sum();
    if ids.len() <= at_once && bytes <= ID_BYTES_AT_ONCE {
        return vec![ids];
    }
    let mut parts = Vec::new();
    let (mut part, mut taken) = (Vec::new(), 0);
    for id in ids {
        let size = bytes_of(&id);
        if !part.is_empty() && (part.len() == at_once || taken + size > ID_BYTES_AT_ONCE) {
            parts.push(std::mem::take(&mut part));
            taken = 0;
        }
        taken += size;
        part.push(id);
    }
    parts.push(part);
    parts
}

/// What the parts of each item found, put together in their order : the rows of all of them, or the first error.
/// The parts of an item follow each other.
fn gathered(found: Vec<(usize, Outcome<Vec<Bson>>)>) -> Vec<(usize, Outcome<Vec<Bson>>)> {
    let mut items: Vec<(usize, Outcome<Vec<Bson>>)> = Vec::new();
    for (index, rows) in found {
        match items.last_mut() {
            Some((last, so_far)) if *last == index => {
                if so_far.is_ok() {
                    match rows {
                        Ok(rows) => {
                            if let Ok(so_far) = so_far {
                                so_far.extend(rows);
                            }
                        }
                        Err(thrown) => *so_far = Err(thrown),
                    }
                }
            }
            _ => items.push((index, rows)),
        }
    }
    items
}

/// How the rows of the table an item refers to are asked for, by the ids found in the rows of the request
/// (`getDataForDeep`). For a virtual field (`linked`) the ids are the ones the rows of the other table refer to.
async fn asking_of(
    app: &App,
    am: &AmData,
    headers: &Document,
    item: &mut Document,
    target: &Target,
    linked: Option<Linked<'_>>,
) -> Outcome<Asking> {
    if target.schema.is_none() && !am.is_documents() {
        return Err(no_schema(target));
    }

    // The column of the target the ids are values of : the one the item or the schema names, else the primary
    // key of the target.
    if named(item, "t_key").is_none() {
        let from_schema = target.column.clone().or_else(|| target.schema.as_deref().and_then(schema::primary_key));
        let key = from_schema.or_else(|| {
            let source_key = named(item, "s_key").unwrap_or_default();
            let column = am
                .schema
                .as_deref()
                .and_then(|schema| schema.get("properties"))
                .and_then(|properties| get_path(properties, &format!("{source_key}.column")))
                .filter(|column| is_truthy(column))
                .map(to_text);
            column.or_else(|| (am.is_documents()).then(|| text::MONGO_ID.to_owned()))
        });
        match key {
            Some(key) => {
                item.insert("t_key", key);
            }
            None => return Err(no_target_key(am, target)),
        }
    }
    let target_key = named(item, "t_key").unwrap_or_else(|| text::MONGO_ID.to_owned());

    let kind = match am.common.user_id() {
        Some(user_id) => context::instance_by_name(app, &target.instance, user_id)
            .await?
            .and_then(|instance| app.engines.kind_of(&instance)),
        None => None,
    };
    let family = kind.as_ref().map(|kind| kind.family);
    let mut select = select_of(app, am, item, target.schema.as_deref(), family, Some(&target_key)).await?;
    // The rows of a virtual field go to their rows by the column which refers to them : a select which leaves it
    // out still reads it, else every row is dropped without a word.
    if let (Some(linked), Bson::Document(projection)) = (&linked, &mut select) {
        let includes = projection
            .values()
            .any(|value| as_number(value).is_some_and(|number| number > 0.0) || matches!(value, Bson::Boolean(true)));
        if includes && !projection.contains_key(linked.column) {
            projection.insert(linked.column, 1);
        }
    }

    let mut body = Document::new();
    body.insert("select", select);
    super::asked::check_deep(app, am, item, target.schema.as_ref()).await?;
    let find = match item.get("find") {
        Some(Bson::Document(find)) => find.clone(),
        _ => Document::new(),
    };
    body.insert("find", find);
    // One row of the request at a time : its rows can be counted off by the database.
    if linked.is_some_and(|linked| linked.one_by_one) {
        body.insert("limit", item.get("limit").cloned().unwrap_or(Bson::Undefined));
        body.insert("skip", item.get("skip").cloned().unwrap_or(Bson::Undefined));
    }
    if let Some(sort) = item.get("sort").filter(|sort| is_truthy(sort)) {
        body.insert("sort", sort.clone());
    }

    let mut headers = headers.clone();
    headers.insert(header::GET_ENCRYPTED_DATA, Bson::Undefined);
    headers.insert(header::ENCRYPTED_PAYLOAD, Bson::Undefined);
    // The rows a `deep` brings for an outside caller are read as the caller reads them : through the hooks of their
    // table (a person scoped to their own rows reads no other row of it through a `deep`), and not from a table closed
    // to the outside. A `deep` of code runs the hooks as the code asked for its own call (`skipHookRunning`), one of
    // API Maker itself without them.
    let internals = Internals {
        skip_api_access_check: am.common.internals.skip_api_access_check,
        ..crate::cache::rows_for(&am.common, Internals::of_rows_for(&am.common.internals))
    }
    .within(&am.common.internals);
    let column = linked.map_or(target_key, |linked| linked.column.to_owned());
    let at_once = ids_at_once(kind.map(|kind| kind.name));
    Ok(Asking { headers, body, column, with_schema: am.schema.is_some(), internals, at_once })
}

/// What a query, or an item of `deep`, selects : the projection for the database (`GetProjectForQuery.main`).
/// The columns the items of its own `deep` read their ids from are selected with it.
///
/// # Errors
///
/// When a selected column is not in the schema, or a table an item of `deep` names has no schema.
pub async fn select_of(
    app: &App,
    am: &AmData,
    item: &mut Document,
    schema: Option<&Document>,
    family: Option<Family>,
    primary_key: Option<&str>,
) -> Outcome<Bson> {
    let grouped = item.get("groupBy").is_some_and(is_truthy);
    let select = item.get("select").cloned().unwrap_or(Bson::Undefined);
    let family = family.unwrap_or_else(|| am.family());
    let mut projection = schema::projection(&select, schema, family, grouped, primary_key)?;
    // What the lists of the table are matched by gets the types of the columns of their items.
    if family == Family::Documents
        && let Some(schema) = schema
    {
        let table = to_schema::Table { schema, family };
        to_schema::selection(table, &mut projection)?;
    }
    if !projection.is_empty() {
        select_for_deep(app, am, schema, item, &mut projection).await?;
    }
    Ok(Bson::Document(projection))
}

/// Adds the columns the items of `deep` read their ids from to a projection (`fillSelectFromDeepItems`).
async fn select_for_deep(
    app: &App,
    am: &AmData,
    schema: Option<&Document>,
    item: &mut Document,
    projection: &mut Document,
) -> Outcome<()> {
    if let Some(Bson::String(names)) = item.get("deep") {
        let names = names_of(names);
        item.insert("deep", names);
    }
    if let Some(Bson::Array(deep)) = item.get_mut("deep") {
        for index in 0..deep.len() {
            // An item given as a name is an item for this pass only.
            let mut parent = match &deep[index] {
                Bson::String(name) => doc! { "s_key": name.clone() },
                Bson::Document(parent) => parent.clone(),
                _ => continue,
            };
            let named_only = matches!(&deep[index], Bson::String(_));
            if !parent.get("selectFromNextDeep").is_some_and(is_truthy) {
                parent.insert("selectFromNextDeep", Document::new());
            }
            let parent_key = parent.get("s_key").map(to_text).unwrap_or_default();
            match schema {
                Some(schema) => {
                    let found = path_in_schema(app, am, None, schema, &parent_key).await?;
                    if !found.is_empty() {
                        schema::select_also(projection, &found);
                    }
                }
                None => schema::select_also(projection, &parent_key),
            }
            if let Some(Bson::String(names)) = parent.get("deep") {
                let names = names_of(names);
                parent.insert("deep", names);
            }

            // An item further on can go through this one : `product_id.category_id` after `product_id`. Its
            // column is one of the rows this item reads, so this item has to select it.
            for next in deep.iter().skip(index + 1) {
                let next_key = match next {
                    Bson::String(name) => name.clone(),
                    Bson::Document(next) => match next.get("s_key") {
                        Some(key) if !matches!(key, Bson::Null | Bson::Undefined) => to_text(key),
                        _ => continue,
                    },
                    _ => continue,
                };
                let below = next_key.replacen(&format!("{parent_key}."), "", 1);
                if below.is_empty() || !next_key.starts_with(&parent_key) {
                    continue;
                }
                let selected = match schema {
                    Some(schema) => path_in_schema(app, am, Some(&parent), schema, &below).await?,
                    None => below,
                };
                if !selected.is_empty()
                    && let Ok(of_next) = parent.get_document_mut("selectFromNextDeep")
                {
                    of_next.insert(selected, 1);
                }
            }
            if !named_only {
                deep[index] = Bson::Document(parent);
            }
        }
    }

    if let Some(Bson::Document(of_next)) = item.get("selectFromNextDeep") {
        for key in of_next.keys() {
            schema::select_also(projection, key);
        }
    }
    Ok(())
}

/// How far a path goes in the schema of the table an item of `deep` refers to ([`item_schema`]), or in the schema
/// itself without an item (`getSchemaFromDeepItem`).
async fn path_in_schema(
    app: &App,
    am: &AmData,
    item: Option<&Document>,
    main: &Document,
    wanted: &str,
) -> Outcome<String> {
    let resolved;
    let schema: &Document = match item {
        None => main,
        Some(item) => {
            resolved = item_schema(app, am, item, main).await?;
            &resolved
        }
    };

    let mut found: Vec<&str> = Vec::new();
    let mut property: Option<Bson> = None;
    for key in wanted.split('.') {
        let below = match &property {
            Some(property) => schema::value_at(property, key).cloned(),
            None => schema.get("properties").and_then(|properties| schema::value_at(properties, key)).cloned(),
        };
        let Some(below) = below.filter(is_truthy) else { break };
        // A virtual column is no column of the table : it is not selected, and the path goes on without it.
        if matches!(&below, Bson::Document(column) if column.get("isVirtualField").is_some_and(is_truthy)) {
            continue;
        }
        property = Some(below);
        found.push(key);
    }
    Ok(found.join("."))
}

/// The schema of the table an item of `deep` refers to, which the paths of the items through it go on in : the table
/// the item names, else the one its column of `main` refers to, else the table of `main` itself. (The Node.js backend
/// takes the table of `main` when the item names none : the column of `customer_id.city_id` was looked for among the
/// columns of the table of `customer_id`, and not selected when `customer_id` selects some columns only.)
///
/// # Errors
///
/// `AM_00067` : the table the item names has no schema.
async fn item_schema(app: &App, am: &AmData, item: &Document, main: &Document) -> Outcome<Arc<Document>> {
    let of_main = |field: &str| main.get_str(field).unwrap_or_default().to_owned();
    if named(item, "t_col").is_none() {
        let source_key = item.get("s_key").map(to_text).unwrap_or_default();
        let reference = main.get("properties").and_then(|properties| schema::value_at(properties, &source_key));
        if let Some(Bson::Document(reference)) = reference
            && reference.get("__type").is_some_and(is_truthy)
            && let Some(collection) = named(reference, "collection").or_else(|| named(reference, "table"))
        {
            let instance = named(item, "t_instance")
                .or_else(|| named(reference, "instance"))
                .unwrap_or_else(|| of_main("instanceName"));
            let database =
                named(item, "t_db").or_else(|| named(reference, "database")).unwrap_or_else(|| of_main("databaseName"));
            // A table without a schema is said so at the turn of the item : here the table of `main` is taken.
            if let Ok(Some(schema)) = resolve_schema(app, am, &collection, Some(&instance), Some(&database)).await {
                return Ok(schema);
            }
        }
    }
    let instance = named(item, "t_instance").unwrap_or_else(|| of_main("instanceName"));
    let database = named(item, "t_db").unwrap_or_else(|| of_main("databaseName"));
    let collection = named(item, "t_col").unwrap_or_else(|| of_main("collectionName"));
    match resolve_schema(app, am, &collection, Some(&instance), Some(&database)).await? {
        Some(schema) => Ok(schema),
        None => Err(Thrown::bad_request(message(
            "AM_00067",
            &[
                ("instanceName", &Bson::String(instance)),
                ("databaseName", &Bson::String(database)),
                ("collectionName", &Bson::String(collection)),
            ],
        ))),
    }
}

/// Whether a request asks for references to be filled.
#[must_use]
pub fn is_asked(deep: Option<&Bson>) -> bool {
    match deep {
        Some(Bson::String(names)) => !names.is_empty(),
        Some(Bson::Array(items)) => !items.is_empty(),
        _ => false,
    }
}

#[cfg(test)]
#[path = "deep_keys_tests.rs"]
pub(super) mod keys_tests;

#[cfg(test)]
mod tests {
    use bson::bson;

    #[test]
    fn the_objects_a_path_leads_to_are_found_through_lists() {
        let mut row = bson::bson!({ "id": 1, "city": { "streets": [{ "name": "a" }, [{ "name": "b" }], 5] } });
        let mut names = Vec::new();
        objects_at(&mut row, &["city", "streets"], &mut |object| {
            names.push(object.get_str("name").unwrap_or("").to_owned());
        });
        assert_eq!(names, ["a", "b"]);
        // Without a path the row itself, and every row of a list.
        let mut rows = bson::bson!([{ "id": 1 }, { "id": 2 }]);
        let mut count = 0;
        objects_at(&mut rows, &[], &mut |_| count += 1);
        assert_eq!(count, 2);
    }

    #[test]
    fn the_first_value_of_a_path_and_a_value_put_at_a_path() {
        let object = doc! { "id": 7, "of": { "ids": [[3, 4], 5] }, "none": Bson::Undefined };
        assert_eq!(first_at(&object, &["id"]), Some(Bson::Int32(7)));
        assert_eq!(first_at(&object, &["of", "ids"]), Some(Bson::Int32(3)));
        assert_eq!(first_at(&object, &["none"]), None);
        assert_eq!(first_at(&object, &["nope", "deeper"]), None);

        let mut object = doc! { "id": 7, "lines": [{ "n": 1 }, { "n": 2 }], "text": "x" };
        set_in(&mut object, &["orders"], bson::bson!([1]));
        // Objects on the way are made, what is no object there is replaced, a list gets it in each object.
        set_in(&mut object, &["made", "here"], Bson::Int32(1));
        set_in(&mut object, &["text", "inner"], Bson::Int32(2));
        set_in(&mut object, &["lines", "seen"], Bson::Boolean(true));
        assert_eq!(
            object,
            doc! {
                "id": 7,
                "lines": [{ "n": 1, "seen": true }, { "n": 2, "seen": true }],
                "text": { "inner": 2 },
                "orders": [1],
                "made": { "here": 1 },
            }
        );
    }

    use super::*;

    #[test]
    fn the_items_of_deep_can_be_named_in_a_text() {
        assert_eq!(names_of("a, b ,,c.d "), [bson!("a"), bson!("b"), bson!("c.d")]);
        assert!(names_of(" , ").is_empty());
    }

    #[test]
    fn deep_is_asked_for_with_a_text_or_a_list() {
        assert!(is_asked(Some(&bson!("a"))));
        assert!(is_asked(Some(&bson!(["a"]))));
        assert!(!is_asked(Some(&bson!(""))));
        assert!(!is_asked(Some(&bson!([]))));
        assert!(!is_asked(Some(&Bson::Undefined)));
        assert!(!is_asked(None));
    }

    /// A request for the orders of MongoDB : below `/api/gen`, or below `/api/schema` with a schema.
    fn am_data(schema: Option<Document>) -> AmData {
        let mut common = crate::request::Common::of_account(Arc::new(Document::new()));
        common.base_params =
            doc! { "apiPath": "acme", "instanceName": "shop", "dbEnvironment": "main", "collection": "orders" };
        if schema.is_some() {
            common.api.schema_type = "SCHEMA";
        }
        AmData {
            common,
            kind: InstanceApi { kind: InstanceApiKind::Query, schema: schema.is_some() },
            schema: schema.map(Arc::new),
            instance: Arc::new(doc! { "name": "shop", "type": "MONGO_DB" }),
            engine: Arc::new(crate::engine::mongo::MongoDb::default()),
            deep_errors: Vec::new(),
            to_caller: false,
            to_code: false,
            rendered: None,
            fills: Fills::default(),
        }
    }

    /// The table `customers`, with a schema or without, and what the schema of the request says of the column.
    fn customers(schema: Option<Document>, property: Option<Bson>) -> Target {
        Target {
            api_path: "acme".to_owned(),
            instance: "shop".to_owned(),
            database: "main".to_owned(),
            collection: "customers".to_owned(),
            column: None,
            schema: schema.map(Arc::new),
            property,
            source: None,
        }
    }

    fn virtual_column() -> Bson {
        bson!({ "__type": "number", "isVirtualField": true, "collection": "orders" })
    }

    #[test]
    fn an_item_with_a_plain_path_reads_one_first_key_of_the_rows() {
        let table = customers(None, None);
        assert_eq!(first_key("customer_id", &table), Some("customer_id"));
        assert_eq!(first_key("lines.product_id", &table), Some("lines"));
        // `$`, brackets and empty steps lead elsewhere than their keys : such an item can touch any value.
        assert_eq!(first_key("lines.$.product_id", &table), None);
        assert_eq!(first_key("lines[0].product_id", &table), None);
        assert_eq!(first_key("a]b", &table), None);
        assert_eq!(first_key("a..b", &table), None);
        assert_eq!(first_key("a.", &table), None);
        assert_eq!(first_key("", &table), None);
        // So can a virtual field : it reads one column of the rows and fills another.
        assert_eq!(first_key("orders", &customers(None, Some(virtual_column()))), None);
    }

    #[test]
    fn a_virtual_field_is_known_by_what_the_schema_says_of_its_column() {
        assert!(is_virtual(&customers(None, Some(virtual_column()))));
        assert!(!is_virtual(&customers(None, Some(bson!({ "__type": "number", "isVirtualField": false })))));
        assert!(!is_virtual(&customers(None, Some(bson!("number")))));
        assert!(!is_virtual(&customers(None, None)));
    }

    #[test]
    fn the_ids_of_a_part_of_the_rows_are_each_found_once() {
        let id = bson::oid::ObjectId::parse_str("60ae24c8c37cd955cc144162").expect("an id");
        let rows = vec![
            bson!({ "id": id, "tags": [1, 2] }),
            bson!({ "id": "60ae24c8c37cd955cc144162", "tags": [2, 3] }),
            bson!({ "id": null, "tags": [] }),
            bson!({ "id": "", "tags": "4" }),
            bson!({ "other": 1 }),
        ];
        let ids = |rows: &[Bson], key: &str| {
            let parts = parts_of_rows(rows, key, 1000);
            assert!(parts.len() <= 1);
            parts.into_iter().next().map(|(_, ids)| ids).unwrap_or_default()
        };
        assert_eq!(ids(&rows, "id"), [bson!(id)]);
        // The value and its text are one id, as the keys of the rows found are.
        assert_eq!(ids(&rows, "tags"), [bson!(1), bson!(2), bson!(3), bson!("4")]);
        assert!(ids(&rows[2..3], "id").is_empty());
        assert!(parts_of_rows(&[], "id", 1000).is_empty());
        // Parts of as many rows as asked : the ids of each part once.
        let parts = parts_of_rows(&rows, "tags", 2);
        assert_eq!(parts, [(2, vec![bson!(1), bson!(2), bson!(3)]), (2, vec![bson!("4")]), (1, Vec::new())]);
    }

    #[test]
    fn the_ids_go_in_the_find_after_what_the_item_asks_for() {
        let asking = Asking {
            headers: doc! { "x-am-response-case": "camelCase" },
            body: doc! { "select": { "name": 1 }, "find": { "active": true, "id": 5 }, "sort": { "name": 1 } },
            column: "id".to_owned(),
            with_schema: true,
            internals: Internals::default(),
            at_once: 2,
        };
        let asked = asking.with(vec![bson!(1), bson!(2)]);
        // An id of the caller's own query is replaced where it was : the order of the body stays.
        assert_eq!(
            asked.body,
            doc! { "select": { "name": 1 }, "find": { "active": true, "id": { "$in": [1, 2] } }, "sort": { "name": 1 } }
        );
        assert_eq!(asked.headers, doc! { "x-am-response-case": "camelCase" });
        assert!(asked.with_schema);
        // Every query of the item starts from the same body.
        let again = asking.with(Vec::new());
        assert_eq!(again.body.get_document("find").expect("a find"), &doc! { "active": true, "id": { "$in": [] } });
        let column_of_its_own = Asking { column: "customer_id".to_owned(), ..asking };
        assert_eq!(
            column_of_its_own.with(vec![bson!(9)]).body.get_document("find").expect("a find"),
            &doc! { "active": true, "id": 5, "customer_id": { "$in": [9] } }
        );
    }

    #[test]
    fn a_query_gives_a_table_as_many_ids_as_its_database_takes() {
        assert_eq!(ids_at_once(Some("MONGO_DB")), crate::consts::DEEP_ROWS_AT_ONCE);
        assert_eq!(ids_at_once(None), crate::consts::DEEP_ROWS_AT_ONCE);
        for kind in ["MYSQL_DB", "MARIA_DB", "POSTGRE_SQL_DB"] {
            assert_eq!(ids_at_once(Some(kind)), 60_000, "{kind}");
        }
    }

    #[test]
    fn ids_are_asked_for_in_parts_and_what_the_parts_found_is_put_together() {
        let ids = |count: i32| (0..count).map(Bson::Int32).collect::<Vec<_>>();
        assert_eq!(parts_of(ids(3), 3), [ids(3)]);
        assert_eq!(parts_of(Vec::new(), 3), [Vec::<Bson>::new()]);
        let parts = parts_of(ids(7), 3);
        assert_eq!(parts.iter().map(Vec::len).collect::<Vec<_>>(), [3, 3, 1]);
        assert_eq!(parts.concat(), ids(7));
        assert_eq!(parts_of(ids(2), 0).len(), 2, "a part holds one id at least");
        // Ids which would make a command of MongoDB too long go in more parts.
        let long = |count: usize| {
            (0..count).map(|n| Bson::String(format!("{n}{}", "x".repeat(1_000_000)))).collect::<Vec<_>>()
        };
        assert_eq!(parts_of(long(9), 1_000_000).iter().map(Vec::len).collect::<Vec<_>>(), [8, 1]);
        let rows: Vec<Bson> = long(9).into_iter().map(|id| bson!({ "id": id })).collect();
        let parts = parts_of_rows(&rows, "id", 1_000_000);
        assert_eq!(parts.iter().map(|(count, ids)| (*count, ids.len())).collect::<Vec<_>>(), [(8, 8), (1, 1)]);
        assert_eq!(bytes_of(&Bson::ObjectId(bson::oid::ObjectId::new())), 21);

        let found = vec![
            (0, Ok(vec![bson!(1)])),
            (0, Ok(vec![bson!(2), bson!(3)])),
            (2, Ok(vec![bson!(9)])),
            (3, Err(Thrown::exception("first"))),
            (3, Ok(vec![bson!(4)])),
            (3, Err(Thrown::exception("second"))),
            (4, Ok(Vec::new())),
            (4, Err(Thrown::exception("lost"))),
        ];
        assert_eq!(
            gathered(found),
            [
                (0, Ok(vec![bson!(1), bson!(2), bson!(3)])),
                (2, Ok(vec![bson!(9)])),
                (3, Err(Thrown::exception("first"))),
                (4, Err(Thrown::exception("lost"))),
            ]
        );
    }

    /// Parts of the lists given, each below the path it names.
    fn parts(lists: Vec<(Option<&str>, Bson)>) -> Vec<Part> {
        lists
            .into_iter()
            .map(|(initial_key, deep)| Part { initial_key: initial_key.map(str::to_owned), deep })
            .collect()
    }

    /// The items of parts which are all what they should be.
    fn items_of(parts: &mut [Part]) -> Items {
        let checks = parts.iter().map(|_| None).collect();
        Items::of(parts, checks)
    }

    #[test]
    fn the_rows_a_bunch_read_are_not_asked_for_again() {
        let asking = |find: Document| Asking {
            headers: Document::new(),
            body: doc! { "select": {}, "find": find },
            column: "_id".to_owned(),
            with_schema: false,
            internals: Internals::default(),
            at_once: 1000,
        };
        let table = customers(None, None);
        let mut remembered = Remembered::default();
        // The first bunch asks for every id ; an id which finds no row is remembered too.
        let (ids, kept) = remembered.split(&table, &asking(doc! {}), vec![bson!(1), bson!(2), bson!(3)]);
        assert_eq!(ids, [bson!(1), bson!(2), bson!(3)]);
        let mut rows = vec![bson!({ "_id": 1, "name": "one" }), bson!({ "_id": 2, "name": "two" })];
        remembered.keep(kept, &mut rows);
        assert_eq!(rows.len(), 2);
        assert_eq!(remembered.rows, 2);
        // The next one asks only for what is new, and gets the rows of the others as they were read.
        let (ids, kept) = remembered.split(&table, &asking(doc! {}), vec![bson!(2), bson!("1"), bson!(3), bson!(4)]);
        assert_eq!(ids, [bson!(4)]);
        let mut rows = vec![bson!({ "_id": 4, "name": "four" })];
        remembered.keep(kept, &mut rows);
        let mut names: Vec<&str> = rows.iter().filter_map(|row| row.as_document()?.get_str("name").ok()).collect();
        names.sort_unstable();
        assert_eq!(names, ["four", "one", "two"]);
        // An item which asks something else of the table has rows of its own.
        let (ids, _) = remembered.split(&table, &asking(doc! { "active": true }), vec![bson!(1)]);
        assert_eq!(ids, [bson!(1)]);
    }

    #[test]
    fn names_are_items_for_one_pass_and_objects_are_items_where_they_are() {
        let mut parts = parts(vec![
            (None, bson!(["customer_id", { "s_key": "product_id" }, 5])),
            (Some("customer_id"), bson!("city_id, state_id")),
            (Some("x"), bson!({ "not": "a list" })),
        ]);
        let mut items = items_of(&mut parts);
        assert_eq!(items.len(), 5);
        assert_eq!(items.parts(), 3);
        items.item(0).expect("a name is an item").insert("t_key", "id");
        items.item(1).expect("an object is an item").insert("t_key", "code");
        assert!(items.item(2).is_none(), "a number is no item");
        assert_eq!(items.item(0).and_then(|item| item.get_str("t_key").ok()), Some("id"));
        assert_eq!((items.part_of(3), items.initial_key(3)), (1, Some("customer_id")));
        assert_eq!(items.item(4).and_then(|item| item.get_str("s_key").ok()), Some("state_id"));
        assert_eq!(items.initial_key(0), None);
        items.put_back(&mut parts);
        // What a name learned is gone with the pass, what an object learned is noted in it.
        assert_eq!(parts[0].deep, bson!(["customer_id", { "s_key": "product_id", "t_key": "code" }, 5]));
        assert_eq!(parts[1].deep, bson!("city_id, state_id"));
        assert_eq!(parts[2].deep, bson!({ "not": "a list" }));
    }

    #[test]
    fn a_part_is_begun_in_its_turn_unless_errors_came_before_it() {
        let mut lists = parts(vec![(None, bson!([])), (Some("a"), bson!([])), (Some("b"), bson!([]))]);
        let mut items = Items::of(&mut lists, vec![None, Some(Thrown::exception("not a list")), None]);
        assert_eq!(items.begin(0, &[]), Ok(true));
        assert_eq!(items.begin(0, &[]), Ok(true), "a part is begun once");
        assert!(!items.is_valid(1));
        // What its check found is thrown at its turn : the parts on the way too.
        assert_eq!(items.begin(2, &[]), Err(Thrown::exception("not a list")));

        let mut lists = parts(vec![(None, bson!([])), (Some("a"), bson!([])), (Some("b"), bson!([]))]);
        let mut items = items_of(&mut lists);
        let errors = [doc! { "code": 400, "message": "wrong" }];
        // The first part of a level is begun whatever came before ; one after errors is not.
        assert_eq!(items.begin(0, &errors), Ok(true));
        assert_eq!(items.begin(1, &[]), Ok(true));
        assert_eq!(items.begin(2, &errors), Ok(false));
        // At the end, every part is checked.
        let mut lists = parts(vec![(None, bson!([])), (Some("a"), bson!([]))]);
        let mut items = Items::of(&mut lists, vec![None, Some(Thrown::exception("bad"))]);
        assert_eq!(items.begin(items.parts(), &[]), Err(Thrown::exception("bad")));
    }

    #[test]
    fn the_rows_of_an_item_go_where_their_ids_are_and_the_place_is_noted() {
        let am = am_data(None);
        let table = customers(None, None);
        let found = || vec![bson!({ "_id": 1, "name": "one" }), bson!({ "_id": 2, "name": "two" })];

        // By `_id` when the item names no column.
        let mut data = bson!([{ "customer_id": 1 }, { "customer_id": [2, 1, 9] }, { "customer_id": 3 }]);
        let mut fills = Fills::default();
        let item = doc! { "s_key": "customer_id" };
        fill_item(&am, &item, "customer_id", &table, found(), &mut data, &mut fills).expect("filled");
        assert_eq!(
            data,
            bson!([
                { "customer_id": { "_id": 1, "name": "one" } },
                { "customer_id": [{ "_id": 2, "name": "two" }, { "_id": 1, "name": "one" }] },
                { "customer_id": 3 },
            ])
        );
        assert!(!fills.is_empty());

        // All the rows of an id, from `skip` on, `limit` of them.
        let orders = vec![
            bson!({ "c": 1, "n": 1 }),
            bson!({ "c": 1, "n": 2 }),
            bson!({ "c": 1, "n": 3 }),
            bson!({ "c": 2, "n": 4 }),
        ];
        let mut data = bson!({ "id": 1, "nested": { "id": 2 } });
        let item = doc! { "s_key": "nested.id", "t_key": "c", "isMultiple": true, "skip": 0, "limit": 5 };
        fill_item(&am, &item, "nested.id", &table, orders.clone(), &mut data, &mut Fills::default()).expect("filled");
        assert_eq!(data, bson!({ "id": 1, "nested": { "id": [{ "c": 2, "n": 4 }] } }));
        let mut data = bson!({ "id": 1 });
        let item = doc! { "s_key": "id", "t_key": "c", "isMultiple": true, "skip": 1, "limit": 1 };
        fill_item(&am, &item, "id", &table, orders, &mut data, &mut Fills::default()).expect("filled");
        assert_eq!(data, bson!({ "id": [{ "c": 1, "n": 2 }] }));
    }

    #[test]
    fn the_table_of_an_item_is_checked_below_api_schema_only() {
        let schema = doc! { "properties": { "id": "number", "name": "string" } };
        let item = doc! { "s_key": "customer_id", "t_key": "id" };
        // Below `/api/gen` nothing is checked.
        assert!(check_target(&am_data(None), &item, &customers(None, None)).is_ok());

        let am = am_data(Some(doc! { "properties": {} }));
        assert!(check_target(&am, &item, &customers(Some(schema.clone()), None)).is_ok());
        assert!(check_target(&am, &doc! { "s_key": "customer_id" }, &customers(Some(schema.clone()), None)).is_ok());
        // A table without a schema, and a column its schema does not have.
        let Err(Thrown::Errors(no_schema)) = check_target(&am, &item, &customers(None, None)) else {
            panic!("a table without a schema is refused")
        };
        let said = no_schema[0].get_str("message").unwrap_or_default();
        assert!(said.contains("customers"), "{said}");
        assert_eq!(no_schema[0].get_i32("code").ok(), Some(400));
        let Err(Thrown::Errors(errors)) =
            check_target(&am, &doc! { "s_key": "customer_id", "t_key": "code" }, &customers(Some(schema), None))
        else {
            panic!("an unknown column is refused")
        };
        assert_eq!(errors[0].get_str("type").ok(), Some("schemaKeyNotFound"));
        assert_eq!(errors[0].get_str("field").ok(), Some("code"));
    }

    #[test]
    fn a_column_the_schema_of_the_request_does_not_have_is_an_error_for_the_client() {
        let am = am_data(Some(doc! { "properties": { "customer_id": { "__type": "number" } } }));
        let mut errors = Vec::new();
        check_source_key(&am, "customer_id", &mut errors);
        assert!(errors.is_empty());
        check_source_key(&am, "nope", &mut errors);
        assert_eq!(errors.len(), 1);
        assert_eq!(
            (errors[0].get_str("type").ok(), errors[0].get_str("field").ok()),
            (Some("schemaKeyNotFound"), Some("nope"))
        );
        // Below `/api/gen` any column can be named.
        let mut errors = Vec::new();
        check_source_key(&am_data(None), "nope", &mut errors);
        assert!(errors.is_empty());
    }

    #[tokio::test]
    async fn an_item_names_its_table_or_is_an_error_for_the_client() {
        let (app, _root) = crate::testing::app().await;
        let am = am_data(None);

        let mut item = doc! { "s_key": "customer_id", "t_col": "customers", "t_key": "id" };
        let mut errors = Vec::new();
        let target = target_of(&app, &am, &mut item, &mut errors).await.expect("no error").expect("a table");
        assert!(errors.is_empty());
        // The instance and the database of the request, when the item names none.
        assert_eq!(
            (target.api_path.as_str(), target.instance.as_str(), target.database.as_str(), target.collection.as_str()),
            ("acme", "shop", "main", "customers")
        );
        // Another database of the same instance.
        let mut item = doc! { "s_key": "x", "t_instance": "shop", "t_db": "db2", "t_col": "c" };
        let target = target_of(&app, &am, &mut item, &mut errors).await.expect("no error").expect("a table");
        assert_eq!((target.instance.as_str(), target.database.as_str()), ("shop", "db2"));
        assert!(errors.is_empty());
        // Another instance : an error for the client, no table.
        let mut item = doc! { "s_key": "x", "t_instance": "other", "t_db": "db2", "t_col": "c" };
        assert!(target_of(&app, &am, &mut item, &mut errors).await.expect("no error").is_none());
        assert_eq!(errors.len(), 1);
        assert_eq!(errors[0].get_str("type").ok(), Some("otherInstance"));
        assert_eq!(errors[0].get_i32("code").ok(), Some(400));
        errors.clear();

        // No table named, and no schema to name one : `AM_00037`.
        let mut item = doc! { "s_key": "customer_id" };
        assert!(target_of(&app, &am, &mut item, &mut errors).await.expect("no error").is_none());
        assert_eq!(errors.len(), 1);
        assert_eq!(errors[0].get_i32("code").ok(), Some(400));
    }

    #[test]
    fn a_table_is_read_from_the_instance_of_the_request_only() {
        assert!(other_instance("shop", "shop").is_none());
        // A request which names no instance (a page of the panel) : nothing to compare.
        assert!(other_instance("", "shop").is_none());
        let refused = other_instance("shop", "crm").expect("another instance");
        assert_eq!(refused.get_str("type").ok(), Some("otherInstance"));
        assert_eq!(refused.get_str("field").ok(), Some("crm"));
        assert!(refused.get_str("message").is_ok_and(|text| text.contains("[shop]") && text.contains("[crm]")));
    }

    #[tokio::test]
    async fn an_item_is_made_ready_with_the_path_of_its_level() {
        let (app, _root) = crate::testing::app().await;
        let am = am_data(None);
        let mut item = doc! { "s_key": "city_id", "t_instance": "shop", "t_db": "main", "t_col": "cities" };
        let ready = prepare(&app, &am, &mut item, Some("customer_id")).await;
        assert_eq!(ready.full_key, "customer_id.city_id");
        assert!(ready.reported.is_empty());
        assert!(matches!(ready.target, Ok(Some(ref target)) if target.collection == "cities"));
        assert!(ready.checked.is_ok());

        let mut item = doc! { "s_key": "customer_id" };
        let ready = prepare(&app, &am, &mut item, None).await;
        assert_eq!(ready.full_key, "customer_id");
        assert_eq!(ready.reported.len(), 1);
        assert!(matches!(ready.target, Ok(None)));
    }

    #[tokio::test]
    async fn a_level_ends_at_the_first_item_which_names_no_table() {
        let (app, _root) = crate::testing::app().await;
        let am = am_data(None);
        let mut data = bson!([{ "customer_id": 1, "product_id": 2 }]);
        // The second item is never reached : nothing is asked of its table.
        let mut deep = bson!(["customer_id", { "s_key": "product_id", "t_col": "products" }]);
        let (mut errors, mut fills) = (Vec::new(), Fills::default());
        populate(&app, &am, &Document::new(), &mut deep, &mut data, &mut errors, &mut fills).await.expect("no error");
        assert_eq!(errors.len(), 1);
        assert_eq!(data, bson!([{ "customer_id": 1, "product_id": 2 }]));
        assert!(fills.is_empty());
        // What the request sent stays as it was sent.
        assert_eq!(deep, bson!(["customer_id", { "s_key": "product_id", "t_col": "products" }]));
    }

    #[tokio::test]
    async fn rows_without_ids_ask_nothing_and_keep_their_values() {
        let (app, _root) = crate::testing::app().await;
        let am = am_data(None);
        let mut data = bson!([{ "name": "a" }, { "name": "b", "customer_id": null }]);
        let mut deep = bson!("customer_id, product_id");
        let mut deep_as_objects = bson!([
            { "s_key": "customer_id", "t_col": "customers" },
            { "s_key": "product_id", "t_col": "products", "deep": [{ "s_key": "category_id", "t_col": "categories" }] },
        ]);
        let (mut errors, mut fills) = (Vec::new(), Fills::default());
        populate(&app, &am, &Document::new(), &mut deep_as_objects, &mut data, &mut errors, &mut fills)
            .await
            .expect("no error");
        assert!(errors.is_empty(), "{errors:?}");
        assert_eq!(data, bson!([{ "name": "a" }, { "name": "b", "customer_id": null }]));
        // Every item put its rows in place, none : the three places are noted.
        let mut noted = Fills::default();
        for keys in [&["customer_id"][..], &["product_id"], &["product_id", "category_id"]] {
            noted.note(keys, How::One, None);
        }
        assert_eq!(format!("{fills:?}"), format!("{noted:?}"));
        // The ids of the rows are read with the column the table is read by : `_id` of MongoDB.
        let first = deep_as_objects.as_array().and_then(|items| items.first()).and_then(Bson::as_document);
        assert!(first.is_some_and(|item| !item.contains_key("t_key")));
        // Names without a table are an error for the client.
        populate(&app, &am, &Document::new(), &mut deep, &mut data, &mut errors, &mut fills).await.expect("no error");
        assert_eq!(errors.len(), 1);
    }

    /// Asks ahead from the first item of a level, as its turn does.
    async fn asked_ahead(app: &Arc<App>, am: &AmData, data: &Bson, items: &mut Items) -> Vec<usize> {
        let initial_key = items.initial_key(0).map(str::to_owned);
        let first = items.item(0).map(|item| item.clone()).expect("an item");
        let ready = prepare(app, am, &mut first.clone(), initial_key.as_deref()).await;
        let Ok(Some(target)) = &ready.target else { panic!("a table") };
        let current = Current { index: 0, full_key: &ready.full_key, target };
        let group = ask_ahead(app, am, &Document::new(), data, items, current, None).await;
        group.into_iter().map(|(index, _, _)| index).collect()
    }

    #[tokio::test]
    async fn the_items_which_read_other_first_keys_are_asked_for_together() {
        let (app, _root) = crate::testing::app().await;
        let am = am_data(None);
        // No row has ids : no query is sent, and what each item found waits for its turn.
        let data = bson!([{ "name": "a" }]);
        let mut lists = parts(vec![(
            None,
            bson!([
                { "s_key": "customer_id", "t_col": "customers" },
                { "s_key": "product_id", "t_col": "products" },
                // Under the first one : its ids are in the rows the first one brings.
                { "s_key": "customer_id.city_id", "t_instance": "shop", "t_db": "main", "t_col": "cities" },
                { "s_key": "warehouse_id", "t_col": "warehouses" },
            ]),
        )]);
        let mut items = items_of(&mut lists);
        assert_eq!(asked_ahead(&app, &am, &data, &mut items).await, [0, 1]);
        let fetched: Vec<bool> = items.fetched.iter().map(Option::is_some).collect();
        assert_eq!(fetched, [true, true, false, false]);
        // The one which reads the first key again was made ready, and stopped the look ahead : the one after it waits.
        let readies: Vec<bool> = items.readies.iter().map(Option::is_some).collect();
        assert_eq!(readies, [false, true, true, false]);
        assert!(matches!(items.fetched[1], Some(Ok(ref rows)) if rows.is_empty()));

        // An item whose path is not plain is asked for alone.
        let mut lists = parts(vec![(
            None,
            bson!([
                { "s_key": "lines.$.product_id", "t_col": "products" },
                { "s_key": "warehouse_id", "t_col": "warehouses" },
            ]),
        )]);
        let mut items = items_of(&mut lists);
        assert_eq!(asked_ahead(&app, &am, &data, &mut items).await, [0]);
        assert!(items.readies.iter().all(Option::is_none));

        // An item which would end the level stops the look ahead : it is made ready, nothing is asked for it.
        let mut lists = parts(vec![(None, bson!([{ "s_key": "customer_id", "t_col": "customers" }, "product_id"]))]);
        let mut items = items_of(&mut lists);
        assert_eq!(asked_ahead(&app, &am, &data, &mut items).await, [0]);
        assert!(items.readies[1].as_ref().is_some_and(|ready| ready.reported.len() == 1));
    }

    #[tokio::test]
    async fn the_deep_below_two_references_is_asked_for_together() {
        let (app, _root) = crate::testing::app().await;
        let am = am_data(None);
        let data = bson!([{ "name": "a" }]);
        let table = |name: &str| bson!({ "s_key": "city_id", "t_instance": "shop", "t_db": "main", "t_col": name });
        // The `deep` below the customer and the one below the product : the same key, below other rows.
        let mut lists = parts(vec![
            (
                Some("customer_id"),
                bson!([table("cities"), { "s_key": "zone_id", "t_instance": "shop", "t_db": "main", "t_col": "zones" }]),
            ),
            (Some("product_id"), bson!([table("cities")])),
            (Some("warehouse_id"), bson!([table("cities")])),
        ]);
        let mut items = Items::of(&mut lists, vec![None, None, Some(Thrown::exception("not a list"))]);
        assert_eq!(asked_ahead(&app, &am, &data, &mut items).await, [0, 1, 2]);
        // A part which is not what it should be is not asked for : its turn says so.
        assert!(items.fetched[3].is_none() && items.readies[3].is_none());
        assert_eq!(items.initial_key(2), Some("product_id"));
    }

    #[tokio::test]
    async fn a_virtual_field_of_no_rows_asks_nothing() {
        let (app, _root) = crate::testing::app().await;
        let am = am_data(None);
        let target = customers(
            None,
            Some(bson!({
                "__type": "number", "isVirtualField": true, "collection": "orders",
                "s_columnVirtualLinker": "_id", "t_columnVirtualLinker": "customer_id",
            })),
        );
        let mut fills = Fills::default();
        let mut item = doc! { "s_key": "orders" };
        let mut data = bson!([]);
        populate_virtual(&app, &am, &Document::new(), &mut item, &target, &mut data, &mut fills)
            .await
            .expect("no error");
        assert_eq!(data, bson!([]));
        // A field whose schema names no columns to link by is left as it is.
        let mut data = bson!([{ "_id": 1 }]);
        let unlinked = customers(None, Some(virtual_column()));
        populate_virtual(&app, &am, &Document::new(), &mut item, &unlinked, &mut data, &mut fills)
            .await
            .expect("no error");
        assert_eq!(data, bson!([{ "_id": 1 }]));
        // Neither is what is no row.
        let mut data = bson!(5);
        populate_virtual(&app, &am, &Document::new(), &mut item, &target, &mut data, &mut fills)
            .await
            .expect("no error");
        assert_eq!(data, bson!(5));
    }
}
