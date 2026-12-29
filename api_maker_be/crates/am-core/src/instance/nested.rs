//! Rows a request saves in other tables on its way, and how they are taken back.
//!
//! A column which refers to another table takes the id of a row of that table, or the row itself : the row is
//! saved there first, through the insert API or, when a row with its key is there already, the update API of
//! that table, and its id takes its place (`saveOrUpdateObjToDbAndGetPrimaryKeyApiCall`). A master save saves
//! each of its rows this way. When a later step of the request fails, what was saved and changed is taken
//! back in the reverse order (`revertTransactions`). The rows of a virtual field are saved once the row they
//! came with is (`saveVirtualFieldTransactions`), by every write which takes rows (save, update and replace by id,
//! master save) : each one gets the value which links it to that row, by the columns the schema names or, when it
//! names none, by the ones `deep` reads them by.

use std::collections::HashMap;
use std::sync::Arc;

use am_value::js::value::{is_truthy, to_text};
use bson::{Bson, Document, doc};
use futures_util::future::BoxFuture;

use super::{context, deep, schema, sql};
use crate::app::App;
use crate::consts::{InstanceApi, InstanceApiKind, header, path as api_path, status};
use crate::error::{Outcome, ResponseError, Thrown};
use crate::request::{AmData, ApiRequest, Common, Internals};
use crate::saving::{Operation, SavedRows, Transaction, Transactions, VirtualRow};

/// What a row of another table is saved for : the request, and what the request did so far.
#[derive(Debug, Clone, Copy)]
pub(super) struct Saving<'a> {
    /// The application.
    pub app: &'a Arc<App>,
    /// What is known about the request.
    pub am: &'a AmData,
    /// The headers of the request.
    pub headers: &'a Document,
    /// What the request selects and which references it asks for : the calls for its other rows get the same.
    pub query: &'a Document,
    /// What the request saved and changed so far.
    pub transactions: &'a Arc<Transactions>,
    /// The row each table got last, on the way of one row of a master save.
    pub saved: Option<&'a Arc<SavedRows>>,
}

/// What saving a row answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Wanted {
    /// The id of the row.
    Id,
    /// The row as its table has it now.
    Row,
}

/// The table a row is saved into.
struct Target {
    api_path: String,
    instance: String,
    database: String,
    collection: String,
    with_schema: bool,
    /// The column a row of the table is found by, when something says which.
    key: Option<String>,
}

impl Target {
    /// The parameters of a call for the table, with the id of a row when the call is about one.
    fn params(&self, id: Option<&Bson>) -> Document {
        let mut params = doc! {
            "apiPath": &self.api_path,
            "instanceName": &self.instance,
            "database": &self.database,
            "collection": &self.collection,
        };
        if let Some(key) = &self.key {
            params.insert("primaryKey", key.clone());
        }
        if let Some(id) = id.filter(|id| !is_blank(id)) {
            params.insert("id", id_text(id));
        }
        params
    }

    fn url(&self, tail: &str) -> String {
        let base = if self.with_schema { api_path::SCHEMA } else { api_path::GEN };
        format!("{base}/{}/{}/{}/{}{tail}", self.api_path, self.instance, self.database, self.collection)
    }

    fn api(&self, kind: InstanceApiKind) -> InstanceApi {
        InstanceApi { kind, schema: self.with_schema }
    }
}

/// The parameter which says that a row is changed whatever its version is (`skipConcurrencyControl`).
const SKIPS_VERSIONS: &str = "skipConcurrencyControl";

/// `isEmptyOrNullOrUndefined` : nothing, `null`, or an empty text.
fn is_blank(value: &Bson) -> bool {
    matches!(value, Bson::Undefined | Bson::Null) || matches!(value, Bson::String(text) if text.is_empty())
}

/// An id as the text a path carries it as.
fn id_text(id: &Bson) -> String {
    match id {
        Bson::ObjectId(id) => id.to_hex(),
        other => to_text(other),
    }
}

/// A request for an API of a table, made inside the process : a request of its own, which is no step of a
/// cycle of the one it is made for.
fn request_of(method: &str, url: String, mut headers: Document, params: Document, internals: Internals) -> ApiRequest {
    let request_id = uuid::Uuid::new_v4().to_string();
    headers.insert(header::REQUEST_ID, request_id.clone());
    ApiRequest {
        method: method.to_owned(),
        url,
        headers,
        params,
        query: Bson::Undefined,
        body: Bson::Undefined,
        internals,
        request_id,
        request_time: 0,
        remote_ip: "127.0.0.1".to_owned(),
        there: None,
        files: None,
        secure: false,
    }
}

/// The errors an API answered with, when it answered with some.
fn errors_of(envelope: &Document) -> Option<Vec<ResponseError>> {
    match envelope.get("errors") {
        Some(Bson::Array(errors)) if !errors.is_empty() => {
            Some(errors.iter().filter_map(|error| error.as_document().cloned()).collect())
        }
        _ => None,
    }
}

/// The table a row given for a column goes into (`baseParamsForApiRequest`) : the instance, the database and the
/// table the schema of the column names, else the ones of the request.
fn table_of(am: &AmData, property: Option<&Document>) -> (String, String, String) {
    let named =
        |name: &str| property.and_then(|property| property.get(name)).filter(|value| is_truthy(value)).map(to_text);
    let of_request = |name: &str| am.common.base_param(name).to_owned();
    (
        named("instance").unwrap_or_else(|| of_request("instanceName")),
        named("database").unwrap_or_else(|| of_request("dbEnvironment")),
        named("collection").or_else(|| named("table")).unwrap_or_else(|| of_request("collection")),
    )
}

/// The name the table of a request goes by among the rows a master save saved ([`SavedRows::key`]).
pub(super) fn saved_key(am: &AmData) -> String {
    SavedRows::key(
        am.common.base_param("instanceName"),
        am.common.base_param("dbEnvironment"),
        am.common.base_param("collection"),
    )
}

/// Saves a row into the table `property` refers to, or into the table of the request when there is no
/// `property` : through the update API when the row carries the key of a row which is there, through the
/// insert API otherwise. What was done is added to the transactions of the request.
///
/// # Errors
///
/// The errors the APIs answer, and [`Thrown::NotDone`] for what is not done here yet.
pub(super) fn save_or_update<'a>(
    saving: Saving<'a>,
    property: Option<&'a Document>,
    row: Bson,
    wanted: Wanted,
) -> BoxFuture<'a, Outcome<Bson>> {
    Box::pin(async move {
        let Saving { app, am, .. } = saving;
        let named =
            |name: &str| property.and_then(|property| property.get(name)).filter(|value| is_truthy(value)).map(to_text);
        let (instance, database, collection) = table_of(am, property);
        let api_path = am.common.api_path().to_owned();
        let found = context::schema(app, &api_path, &instance, &database, &collection).await?;
        let key = named("column").or_else(|| found.as_deref().and_then(schema::primary_key));
        let target = Target { api_path, instance, database, collection, with_schema: found.is_some(), key };
        // What the request says of the versions of rows goes with every row it saves (`baseParamsForApiRequest`) :
        // a master save of code changes a row whatever its version is, unless the code asks for the check.
        let params = |id: Option<&Bson>| {
            let mut params = target.params(id);
            if let Some(skips) = am.common.base_params.get(SKIPS_VERSIONS) {
                params.insert(SKIPS_VERSIONS, skips.clone());
            }
            params
        };

        let mut row = row;
        let id = target
            .key
            .as_deref()
            .and_then(|key| row.as_document().and_then(|row| row.get(key)))
            .cloned()
            .unwrap_or(Bson::Undefined);
        // The other columns of a key of several : the row is found, changed and taken back by all of them, or it would be the
        // row of somebody else which has the same first one.
        let others = other_columns(found.as_deref(), target.key.as_deref());
        let mut headers = saving.headers.clone();
        headers.insert(header::GET_ENCRYPTED_DATA, Bson::Undefined);
        // The row is looked for and saved as the caller of the request would do it with the APIs of its table : for an
        // outside caller through the hooks of the table, so a row the caller may not read is not found (and its key
        // can not be inserted twice), nor changed. For code and for API Maker itself, as their own, without the hooks.
        let common = &saving.am.common;
        let inside = Internals { saved: saving.saved.cloned(), ..Internals::of_rows_for(&common.internals) };
        let inside = common.within(inside);

        // A row which carries its key is changed when it is there, and inserted with that key when it is not.
        let mut before: Option<Document> = None;
        if let (false, Some(key)) = (is_blank(&id), target.key.as_deref()) {
            let mut asked = headers.clone();
            asked.insert(header::ENCRYPTED_PAYLOAD, Bson::Undefined);
            let url = target.url(&format!("/get-by-id/{}/{key}", id_text(&id)));
            let about = Internals { beside: values_of(&row, &others).map(Arc::new), ..inside.clone() };
            let request = request_of("GET", url, asked, params(Some(&id)), about);
            let envelope = super::call(app, request, target.api(InstanceApiKind::GetById)).await?;
            if let Some(errors) = errors_of(&envelope) {
                return Err(Thrown::Errors(errors));
            }
            if let Some(Bson::Document(there)) = envelope.get("data")
                && there.get(key).is_some_and(|value| !matches!(value, Bson::Undefined))
            {
                if let Bson::Document(columns) = &mut row {
                    columns.remove(key);
                }
                // The row as JSON has it : that is what is written back when the request fails later.
                let json = am_value::json::to_string(&Bson::Document(there.clone()));
                let mut as_it_was = match am_value::json::parse(&json) {
                    Ok(Bson::Document(as_it_was)) => as_it_was,
                    _ => there.clone(),
                };
                as_it_was.remove(key);
                before = Some(as_it_was);
            }
        }

        let update = before.is_some();
        let (method, tail, kind) = if update {
            let key = target.key.as_deref().unwrap_or_default();
            ("PUT", format!("/update-by-id/{}/{key}", id_text(&id)), InstanceApiKind::UpdateById)
        } else {
            ("POST", "/save-single-or-multiple".to_owned(), InstanceApiKind::BulkInsert)
        };
        let beside = if update { values_of(&row, &others).map(Arc::new) } else { None };
        let internals = Internals { transactions: Some(Arc::clone(saving.transactions)), beside, ..inside };
        let mut request = request_of(method, target.url(&tail), headers, params(Some(&id)), internals);
        let (query, added) = query_for(saving.query, wanted, found.as_deref(), &others);
        request.query = Bson::Document(query);
        request.body = row;
        // The functions of the schema of that table run where the ones of this request do.
        request.there = saving.am.common.functions.there();
        let mut envelope = super::call(app, request, target.api(kind)).await?;
        let errors = errors_of(&envelope);
        let data = envelope.remove("data").unwrap_or(Bson::Undefined);

        // What was done is noted : it is taken back when the request fails further on.
        let key = target.key.clone().unwrap_or_default();
        let key_of = |row: &Bson| row.as_document().and_then(|row| row.get(&key)).cloned().unwrap_or(Bson::Undefined);
        let done = |id: Bson, now: &Bson, before: Option<Document>| Transaction {
            operation: if update { Operation::Update } else { Operation::Insert },
            params: target.params(Some(&id)),
            primary_key: key.clone(),
            beside: values_of(now, &others).unwrap_or_default(),
            headers: saving.headers.clone(),
            before,
            virtual_row: None,
            of_code: of_code(saving.am),
        };
        let note = |data: &Bson, before: Option<Document>| match data {
            Bson::Array(rows) if !update => {
                for row in rows {
                    saving.transactions.push(done(key_of(row), row, None));
                }
            }
            Bson::Document(_) => saving.transactions.push(done(key_of(data), data, before)),
            _ if update => saving.transactions.push(done(id.clone(), &Bson::Undefined, before)),
            _ => {}
        };
        if let Some(errors) = errors {
            // A row whose rows of virtual fields could not be saved was saved itself : it comes back with the
            // errors, and is noted so that it is taken back with the rest of the request.
            if is_truthy(&data) {
                note(&data, before);
            }
            return Err(Thrown::Errors(errors));
        }
        note(&data, before);
        Ok(match wanted {
            Wanted::Id => key_of(&data),
            Wanted::Row => without(data, &added),
        })
    })
}

/// The columns of the key of a table beside the one a row of it is found by. None for a key of one column, and for a row which
/// is found by a column which is not of the key.
fn other_columns(schema: Option<&Document>, by: Option<&str>) -> Vec<String> {
    let key = schema.map(schema::key_columns).unwrap_or_default();
    if !key.iter().any(|column| Some(column.as_str()) == by) {
        return Vec::new();
    }
    key.into_iter().filter(|column| Some(column.as_str()) != by).collect()
}

/// The values a row has in these columns : `None` when it has none.
fn values_of(row: &Bson, columns: &[String]) -> Option<Document> {
    let row = row.as_document()?;
    let value = |column: &String| Some((column.clone(), row.get(column).filter(|value| !is_blank(value))?.clone()));
    Some(columns.iter().filter_map(value).collect::<Document>()).filter(|values| !values.is_empty())
}

/// The query of the call which saves a row (`req.query`, handed on). What the request selects shapes the rows it
/// answers, not what is read back of the rows it saves on its way, which the rows below them are linked to. A row given
/// for a column (`Wanted::Id`) is read whole. A row of the request itself is read with the columns its virtual fields
/// name to link by (`s_columnVirtualLinker`), and with the `others` of its key : the ones the selection gets for that are given
/// back, to be taken out of the answer ([`without`]). (The first one of its key comes with every selection.)
fn query_for(
    asked: &Document,
    wanted: Wanted,
    schema: Option<&Document>,
    others: &[String],
) -> (Document, Vec<String>) {
    let mut query = asked.clone();
    let added = match wanted {
        Wanted::Id => {
            query.remove("select");
            Vec::new()
        }
        Wanted::Row => {
            let mut needed = others.to_vec();
            if let Some(properties) = schema.and_then(|schema| schema.get_document("properties").ok()) {
                named_linkers(properties, &mut needed);
            }
            query.get_mut("select").map(|select| kept_in(select, &needed)).unwrap_or_default()
        }
    };
    (query, added)
}

/// The columns the virtual fields of a schema name to link their rows by (`s_columnVirtualLinker`), at any depth.
fn named_linkers(properties: &Document, columns: &mut Vec<String>) {
    for property in properties.values() {
        let described = match property {
            Bson::Array(items) => items.first(),
            other => Some(other),
        };
        let Some(Bson::Document(described)) = described else { continue };
        if described.get("isVirtualField").is_some_and(is_truthy) {
            if let Some(column) = described.get("s_columnVirtualLinker").filter(|column| is_truthy(column)).map(to_text)
                && !columns.contains(&column)
            {
                columns.push(column);
            }
        } else if !described.contains_key("__type") {
            named_linkers(described, columns);
        }
    }
}

/// Makes a selection (`{ name: 1 }`, `{ pincode: 0 }`) keep the columns `needed`, and gives the ones it added or no
/// longer leaves out. A column at a path (`address.code`) is left as the selection has it.
fn kept_in(select: &mut Bson, needed: &[String]) -> Vec<String> {
    let Bson::Document(fields) = select else { return Vec::new() };
    let is = |value: Option<&Bson>, number: f64| value.and_then(am_value::js::value::as_number) == Some(number);
    let includes = fields.iter().any(|(name, value)| name != "_id" && is(Some(value), 1.0));
    let mut added = Vec::new();
    for column in needed.iter().filter(|column| !column.contains('.')) {
        let given = fields.get(column);
        if includes {
            // Selected, by itself or with what is below it.
            let below = format!("{column}.");
            if is(given, 1.0) || fields.keys().any(|name| name.starts_with(&below)) {
                continue;
            }
            fields.insert(column.clone(), 1);
        } else if is(given, 0.0) {
            fields.remove(column);
        } else {
            continue;
        }
        added.push(column.clone());
    }
    added
}

/// A row as the selection of the request has it : without the columns [`query_for`] added to it.
fn without(mut data: Bson, added: &[String]) -> Bson {
    if let Bson::Document(row) = &mut data {
        for column in added {
            row.remove(column);
        }
    }
    data
}

/// Takes back what a request saved and changed (`revertTransactions`) : the rows which were changed get the
/// columns they had, then the rows which were inserted are removed, the last one first. Gives what went wrong
/// on the way, in the words of a revert which failed.
pub(super) async fn revert(app: &Arc<App>, am: &Common, transactions: &Transactions) -> Vec<ResponseError> {
    let all = transactions.all();
    let done =
        |operation: Operation| all.iter().filter(move |done| done.operation == operation && done.virtual_row.is_none());
    let mut failed: Vec<ResponseError> = Vec::new();
    for changed in done(Operation::Update) {
        let Some(before) = changed.before.clone() else { continue };
        let tail =
            format!("/update-by-id/{}/{}", changed.params.get_str("id").unwrap_or_default(), changed.primary_key);
        let internals = Internals { is_internal_api_call: true, skip_hook_execution: true, ..Internals::default() };
        let kind = InstanceApiKind::UpdateById;
        failed.extend(taken_back(app, am, changed, ("PUT", &tail, kind), Bson::Document(before), internals).await);
    }
    // The inserted rows go, the last one first. A row another one still refers to (a foreign key) can not go
    // before it : such rows are tried again once the others went, as long as a round removes something.
    let mut pending: Vec<&Transaction> = done(Operation::Insert).collect();
    pending.reverse();
    loop {
        let mut left = Vec::new();
        let mut errors = Vec::new();
        for inserted in &pending {
            let tail = format!("/{}/{}", inserted.params.get_str("id").unwrap_or_default(), inserted.primary_key);
            let internals = Internals {
                is_internal_api_call: true,
                skip_hook_execution: true,
                skip_api_access_check: true,
                ..Internals::default()
            };
            let kind = InstanceApiKind::DeleteById;
            let answered = taken_back(app, am, inserted, ("DELETE", &tail, kind), Bson::Undefined, internals).await;
            if !answered.is_empty() {
                left.push(*inserted);
                errors.extend(answered);
            }
        }
        if left.is_empty() || left.len() == pending.len() {
            failed.extend(errors);
            break;
        }
        pending = left;
    }
    for error in &mut failed {
        let said = error.get("message").cloned().unwrap_or(Bson::Undefined);
        error.insert("systemMessage", said);
        error.insert("message", "Revert operation failed.");
    }
    failed
}

/// One call which takes back what was done to a row. Gives the errors it answered.
async fn taken_back(
    app: &Arc<App>,
    am: &Common,
    done: &Transaction,
    (method, tail, kind): (&str, &str, InstanceApiKind),
    body: Bson,
    internals: Internals,
) -> Vec<ResponseError> {
    let of = |name: &str| done.params.get_str(name).unwrap_or_default().to_owned();
    let (api_path, instance, database, collection) =
        (of("apiPath"), of("instanceName"), of("database"), of("collection"));
    // Whether the table has a schema says which of its APIs is called.
    let with_schema = matches!(context::schema(app, &api_path, &instance, &database, &collection).await, Ok(Some(_)));
    let target = Target { api_path, instance, database, collection, with_schema, key: Some(done.primary_key.clone()) };
    let mut headers = done.headers.clone();
    headers.insert(header::GET_ENCRYPTED_DATA, Bson::Undefined);
    headers.insert(header::ENCRYPTED_PAYLOAD, Bson::Undefined);
    // What was done for a call of code is taken back by a call of code.
    let internals = match done.of_code {
        Some(skips_hooks) => internals.within(&Internals {
            is_api_request_from_user: Some(false),
            skip_hook_execution: skips_hooks,
            ..Internals::default()
        }),
        None => internals,
    };
    // (What was written in the transaction a hook of the request opened is there in it only.)
    let internals = am.of_its_sender(Internals { beside: Some(Arc::new(done.beside.clone())), ..internals });
    let mut params = done.params.clone();
    // A row goes back to what it was, whatever its version is by now. (api_maker_be checks the version here when
    // the request did : the row it changed is then left changed, with "Revert operation failed.".)
    if matches!(kind, InstanceApiKind::UpdateById) {
        params.insert(SKIPS_VERSIONS, "true");
    }
    let mut request = request_of(method, target.url(tail), headers, params, internals);
    request.body = body;
    match super::call(app, request, target.api(kind)).await {
        Ok(envelope) => errors_of(&envelope).unwrap_or_default(),
        Err(Thrown::Errors(errors)) => errors,
        Err(Thrown::Exception(exception)) => vec![doc! { "message": exception.message }],
        Err(Thrown::NotDone(what)) => {
            vec![doc! { "message": format!("This server does not do {what} yet : the row could not be taken back.") }]
        }
    }
}

/// Whether the request a row is saved for is a call of code, and whether such a call skips hooks.
fn of_code(am: &AmData) -> Option<bool> {
    (am.common.internals.is_api_request_from_user == Some(false)).then_some(am.common.internals.skip_hook_execution)
}

/// Notes the row of a virtual field (`buildTransactionForVirtualField`) : the request saves it once it saved the
/// row it came with, the row at `place` among its rows. `field` is the path of the field in that row.
pub(super) fn note_virtual(saving: &Saving<'_>, place: usize, field: String, property: Document, row: Bson) {
    let request_id = saving.am.common.request_id.clone();
    saving.transactions.push(Transaction {
        operation: Operation::Insert,
        params: saving.am.common.base_params.clone(),
        primary_key: String::new(),
        beside: Document::new(),
        headers: saving.headers.clone(),
        before: None,
        virtual_row: Some(VirtualRow { place, field, property, row, request_id }),
        of_code: of_code(saving.am),
    });
}

/// Finds the columns the rows of each virtual field the request noted are linked by ([`linkers`]), before anything is
/// written : a field whose rows can not be linked refuses the request.
///
/// # Errors
///
/// The error for the client of the first field whose rows can not be linked, and what reading a schema throws.
pub(super) async fn check_links(saving: &Saving<'_>) -> Outcome<()> {
    for (field, property) in saving.transactions.virtual_fields(&saving.am.common.request_id) {
        linkers(saving, &field, &property).await?;
    }
    Ok(())
}

/// Saves the rows of virtual fields the request noted (`saveVirtualFieldTransactions`), once it saved its own rows :
/// `parents` are those rows as they are now, in the order of the request (see [`parents_of_inserted`] and
/// [`parent_of_changed`]). Each row gets the value which links it to the row it came with first : the value of that
/// row in the column it is linked by goes into the column of the rows which holds it ([`linkers`]). Each row is then
/// inserted, or updated when it carries the key of a row which is there, like any row of a master save. A row whose
/// row is not known (an update of a row which is not there) is not saved : it would belong to nothing. (The Node.js
/// backend links them on the way of a master save only, and saves the others without a link.)
///
/// The rows a call made on the way noted are left to that call : a row of another table the row refers to is saved
/// before the row, and saves the rows of its own virtual fields then. (The Node.js backend saves every row noted so
/// far there, before the row they belong to is saved : they get no link, or the one of another row of its table.)
///
/// # Errors
///
/// The errors the APIs answer, an error for the client when the rows can not be linked (none of them is saved then),
/// and [`Thrown::NotDone`] for what is not done here yet.
pub(super) async fn save_virtual(saving: Saving<'_>, parents: &[Option<Document>]) -> Outcome<()> {
    let noted = saving.transactions.take_virtual(&saving.am.common.request_id);
    if noted.is_empty() {
        return Ok(());
    }
    // Every link is made before a row is saved : a row of a field which goes into the same table (the categories below
    // a category) changes nothing of the rows the others are linked to.
    let mut linked: Vec<(String, (String, String))> = Vec::new();
    let mut rows = Vec::with_capacity(noted.len());
    for VirtualRow { place, field, property, mut row, .. } in noted {
        let Some(source) = parents.get(place).and_then(Option::as_ref) else { continue };
        if let Bson::Document(columns) = &mut row {
            let found = linked.iter().find(|(known, _)| *known == field).map(|(_, columns)| columns.clone());
            let (by, to) = match found {
                Some(columns) => columns,
                None => {
                    let columns = linkers(&saving, &field, &property).await?;
                    linked.push((field.clone(), columns.clone()));
                    columns
                }
            };
            // No value : nothing would ever find the rows by it.
            let Some(value) = value_at(source, &by).filter(|value| !matches!(value, Bson::Null | Bson::Undefined))
            else {
                let table = saving.am.common.base_param("collection");
                return Err(not_linked(&field, table, &format!("the row has no value in '{by}'")));
            };
            set_at(columns, &to, value.clone());
        }
        rows.push((property, row));
    }
    for (property, row) in rows {
        save_or_update(saving, Some(&property), row, Wanted::Id).await?;
    }
    Ok(())
}

/// The rows an insert saved, as the rows of their virtual fields are linked to them, in the order of the request :
/// each row as it was written (`rows`, converted), with what the database says it is found by (`found` : its key, or a number the
/// database counted for it), and over it what was read back of it (`saved` : a row, or a list in the order the database gives).
/// The database fills what was not written (an id it counts, a default) ; what was written fills what a selection left out of the
/// answer. The `key` of a row which nothing finds is not known, whatever it came with : nothing is linked to the row of somebody
/// else.
#[must_use]
pub(super) fn parents_of_inserted(
    rows: &Bson,
    found: &[Option<Document>],
    saved: &Bson,
    key: &[String],
) -> Vec<Option<Document>> {
    let written: Vec<&Bson> = match rows {
        Bson::Array(rows) => rows.iter().collect(),
        row => vec![row],
    };
    let read: Vec<&Document> = match saved {
        Bson::Array(rows) => rows.iter().filter_map(Bson::as_document).collect(),
        Bson::Document(row) => vec![row],
        _ => Vec::new(),
    };
    // The rows which were read, by the values of the columns they were found by.
    let mut by_columns: Vec<(Vec<&String>, HashMap<String, &Document>)> = Vec::new();
    written
        .iter()
        .enumerate()
        .map(|(place, row)| {
            let mut parent = row.as_document().cloned().unwrap_or_default();
            let by = match found.get(place) {
                Some(Some(by)) => by,
                Some(None) => {
                    key.iter().for_each(|column| drop(parent.remove(column)));
                    return Some(parent);
                }
                None => {
                    // A table without a key : the one row read back is the one row written.
                    if key.is_empty() && written.len() == 1 && read.len() == 1 {
                        parent.extend(read[0].clone());
                    }
                    return Some(parent);
                }
            };
            let columns: Vec<&String> = by.keys().collect();
            let at = by_columns.iter().position(|(known, _)| *known == columns).unwrap_or_else(|| {
                let key_of = |row: &Document| sql::text_of_key(row, columns.iter().copied());
                let rows = read.iter().filter_map(|row| Some((key_of(row)?, *row))).collect();
                by_columns.push((columns.clone(), rows));
                by_columns.len() - 1
            });
            let wanted = sql::text_of_key(by, columns.iter().copied());
            let there = wanted.and_then(|wanted| by_columns[at].1.get(&wanted).copied());
            parent.extend(by.clone());
            if let Some(there) = there {
                parent.extend(there.clone());
            }
            Some(parent)
        })
        .collect()
}

/// The row an update by id changed, as the rows of its virtual fields are linked to it : what the update answered
/// and, when it answered the row as it was (`returnDocument=before`), the columns the request gave over it. `None`
/// when no row was changed.
#[must_use]
pub(super) fn parent_of_changed(answered: &Bson, sent: &Bson, before: bool) -> Option<Document> {
    let Bson::Document(row) = answered else { return None };
    let mut parent = row.clone();
    if before && let Bson::Document(sent) = sent {
        for (column, value) in sent.iter().filter(|(column, _)| !column.starts_with('$')) {
            parent.insert(column.clone(), value.clone());
        }
    }
    Some(parent)
}

/// The columns the rows of a virtual field are linked to their row by : the column of the table of the row whose value
/// they hold (`s_columnVirtualLinker`), and the column of their table which holds it (`t_columnVirtualLinker`). What
/// the schema of the field names counts ; what it leaves out is found as `deep` finds it : the primary key of the table
/// of the row, and the one column of the table of the rows which refers to that table
/// ([`deep::referring_column_of`]) : the items of an order hold its `_id` in their `order_id`.
///
/// # Errors
///
/// An error for the client, which says what to name, when a column can not be found.
async fn linkers(saving: &Saving<'_>, field: &str, property: &Document) -> Outcome<(String, String)> {
    let Saving { app, am, .. } = *saving;
    let named = |name: &str| property.get(name).filter(|value| is_truthy(value)).map(to_text);
    let table = am.common.base_param("collection");
    let source = am.schema.as_deref();
    let Some(by) = named("s_columnVirtualLinker").or_else(|| source.and_then(schema::primary_key)) else {
        return Err(not_linked(
            field,
            table,
            &format!(
                "'{table}' has no primary key. Name the column of '{table}' they hold with 's_columnVirtualLinker'"
            ),
        ));
    };
    if let Some(to) = named("t_columnVirtualLinker") {
        return Ok((by, to));
    }
    let (instance, database, collection) = table_of(am, Some(property));
    let api_path = am.common.api_path();
    let rows = match source {
        Some(_) => context::schema(app, api_path, &instance, &database, &collection).await?,
        None => None,
    };
    let to = match (source, rows.as_deref()) {
        (Some(source), Some(rows)) => deep::referring_column_of(app, api_path, source, rows).await,
        _ => None,
    };
    match to {
        Some(to) => Ok((by, to)),
        // No column of the rows refers to the table, two do, or the rows have no schema.
        None => Err(not_linked(
            field,
            table,
            &format!(
                "it is not known which column of '{collection}' holds the '{by}' of '{table}'. Name it with 't_columnVirtualLinker'"
            ),
        )),
    }
}

/// The error for the rows of a virtual field which can not be linked to their row of `table`, and why.
fn not_linked(field: &str, table: &str, why: &str) -> Thrown {
    let message =
        format!("The rows of the virtual field '{field}' can not be linked to their row of '{table}' : {why}.");
    Thrown::Errors(vec![doc! { "field": field, "message": message, "code": status::BAD_REQUEST }])
}

/// The value at a column of a row, or at a path of names through its objects (`address.code`).
fn value_at<'r>(row: &'r Document, path: &str) -> Option<&'r Bson> {
    if let Some(value) = row.get(path) {
        return Some(value);
    }
    let mut steps = path.split('.');
    let mut value = row.get(steps.next()?)?;
    for step in steps {
        value = value.as_document()?.get(step)?;
    }
    Some(value)
}

/// Puts a value at a column of a row, or at a path of names through its objects : the objects on the way are made
/// when they are not there.
fn set_at(row: &mut Document, path: &str, value: Bson) {
    match path.split_once('.') {
        Some((first, rest)) if !first.is_empty() && !rest.is_empty() => {
            if !matches!(row.get(first), Some(Bson::Document(_))) {
                row.insert(first, Document::new());
            }
            if let Some(Bson::Document(inner)) = row.get_mut(first) {
                set_at(inner, rest, value);
            }
        }
        _ => {
            row.insert(path, value);
        }
    }
}

/// Gives a row the ids of the rows which were saved before it on the way of a master save
/// (`setKeysFromPreviouslySavedDAta`) : a column which refers to a table that got a row, and has no value,
/// gets the value of the column it refers to : the one its schema names, else the primary key of that table, the
/// column `deep` reads its rows by. (The Node.js backend needs the column named.)
pub(super) fn keys_from_saved(properties: &Bson, row: &mut Bson, params: &Document, saved: &SavedRows) {
    if saved.is_empty() {
        return;
    }
    let (Bson::Document(properties), Bson::Document(row)) = (properties, row) else { return };
    for (name, described) in properties {
        let Bson::Document(described) = described else { continue };
        if !described.get("__type").is_some_and(is_truthy) {
            if let Some(inner) = row.get_mut(name) {
                keys_from_saved(&Bson::Document(described.clone()), inner, params, saved);
            }
            continue;
        }
        let asks = |flag: &str| described.get(flag).is_some_and(is_truthy);
        // A key, and what the database or API Maker counts or makes, is never taken from another row. A virtual field
        // holds no value : its rows are saved once the row is.
        if asks("isPrimaryKey")
            || asks("isAutoIncrementByDB")
            || asks("isAutoIncrementByAM")
            || asks("isAutoGenerateByAM")
            || asks("isVirtualField")
        {
            continue;
        }
        let column = described.get("column").filter(|column| is_truthy(column)).map(to_text);
        if column.is_none() && !asks("collection") && !asks("table") {
            continue;
        }
        let named = |names: &[&str], of_request: &str| {
            names
                .iter()
                .filter_map(|name| described.get(*name))
                .find(|value| is_truthy(value))
                .map(to_text)
                .unwrap_or_else(|| params.get_str(of_request).unwrap_or_default().to_owned())
        };
        let instance = named(&["instance"], "instanceName");
        let database = named(&["database"], "dbEnvironment");
        let collection = named(&["collection", "table"], "collection");
        if instance.is_empty() || database.is_empty() || collection.is_empty() {
            continue;
        }
        if !matches!(row.get(name), None | Some(Bson::Undefined)) {
            continue;
        }
        let key = SavedRows::key(&instance, &database, &collection);
        let Some(column) = column.or_else(|| saved.primary_key(&key)) else { continue };
        if let Some(Bson::Document(source)) = saved.get(&key) {
            row.insert(name.clone(), source.get(&column).cloned().unwrap_or(Bson::Undefined));
        }
    }
}

#[cfg(test)]
mod tests {
    use bson::bson;

    use super::*;

    #[test]
    fn a_row_gets_the_ids_of_the_rows_saved_before_it() {
        let properties = bson!({
            "state_id": { "__type": "number", "isPrimaryKey": true, "isAutoIncrementByDB": true },
            "name": "string",
            "country_id": { "__type": "number", "table": "countries", "column": "country_id" },
            "region_id": { "__type": "number", "table": "regions", "column": "region_id" },
            "made_by": { "__type": "number", "table": "countries", "column": "country_id", "isAutoGenerateByAM": true },
            "inner": { "country_id": { "__type": "number", "collection": "countries", "column": "country_id" } },
        });
        let params = doc! { "instanceName": "mysql", "dbEnvironment": "shop", "collection": "states" };
        let saved = SavedRows::default();
        let mut row = bson!({ "name": "Gujarat", "inner": {} });

        // Nothing was saved yet : nothing is taken.
        keys_from_saved(&properties, &mut row, &params, &saved);
        assert_eq!(row, bson!({ "name": "Gujarat", "inner": {} }));

        saved.set(SavedRows::key("mysql", "shop", "countries"), bson!({ "country_id": 91, "name": "India" }), None);
        keys_from_saved(&properties, &mut row, &params, &saved);
        assert_eq!(row, bson!({ "name": "Gujarat", "inner": { "country_id": 91 }, "country_id": 91 }));

        // A value which is given stays.
        let mut given = bson!({ "name": "Goa", "country_id": 5 });
        keys_from_saved(&properties, &mut given, &params, &saved);
        assert_eq!(given, bson!({ "name": "Goa", "country_id": 5 }));
    }

    #[test]
    fn a_reference_which_names_no_column_takes_the_primary_key_of_the_row_saved_before_it() {
        let properties = bson!({
            "name": "string",
            // No column named : the key of the branches.
            "branch_id": { "__type": "number", "table": "branches", "validations": { "required": true } },
            "manager": { "__type": "number", "table": "managers" },
            "region_code": { "__type": "string", "table": "regions", "column": "code" },
            // No table : a plain column, never filled from another row, whatever was saved of this table.
            "note": { "__type": "string" },
            // A virtual field holds no value.
            "cscs": { "__type": "number", "isVirtualField": true, "table": "branches" },
        });
        let params = doc! { "instanceName": "mysql", "dbEnvironment": "shop", "collection": "cps" };
        let saved = SavedRows::default();
        let row_of = |table: &str| SavedRows::key("mysql", "shop", table);
        saved.set(row_of("branches"), bson!({ "id": 7, "name": "Mumbai" }), Some("id".to_owned()));
        saved.set(row_of("regions"), bson!({ "region_id": 3, "code": "W" }), Some("region_id".to_owned()));
        // A table whose key is not known gives nothing to a column which names none.
        saved.set(row_of("managers"), bson!({ "id": 2 }), None);
        saved.set(row_of("cps"), bson!({ "id": 40, "note": "of another person" }), Some("id".to_owned()));
        let mut row = bson!({ "name": "Tinesh" });
        keys_from_saved(&properties, &mut row, &params, &saved);
        assert_eq!(row, bson!({ "name": "Tinesh", "branch_id": 7, "region_code": "W" }));
    }

    #[test]
    fn a_call_for_a_row_names_its_table_and_the_row() {
        let target = Target {
            api_path: "test".to_owned(),
            instance: "mysql".to_owned(),
            database: "shop".to_owned(),
            collection: "states".to_owned(),
            with_schema: true,
            key: Some("state_id".to_owned()),
        };
        assert_eq!(
            target.url("/update-by-id/7/state_id"),
            "/api/schema/test/mysql/shop/states/update-by-id/7/state_id"
        );
        assert_eq!(
            target.params(Some(&bson!(7))),
            doc! {
                "apiPath": "test", "instanceName": "mysql", "database": "shop", "collection": "states",
                "primaryKey": "state_id", "id": "7",
            }
        );
        // No id, no row to name.
        assert!(!target.params(Some(&Bson::Null)).contains_key("id"));
        assert!(!target.params(None).contains_key("id"));
        let id = bson::oid::ObjectId::parse_str("60ae24c8c37cd955cc144162").unwrap_or_default();
        assert_eq!(id_text(&Bson::ObjectId(id)), "60ae24c8c37cd955cc144162");
    }

    #[test]
    fn the_errors_of_an_answer_are_found() {
        assert_eq!(errors_of(&doc! { "success": true, "data": [] }), None);
        assert_eq!(errors_of(&doc! { "errors": [] }), None);
        assert_eq!(errors_of(&doc! { "errors": [{ "message": "no" }] }), Some(vec![doc! { "message": "no" }]));
    }

    #[test]
    fn the_value_which_links_a_row_is_read_and_written_at_a_column_or_a_path() {
        let saved = doc! { "id": 7, "info": { "code": "GJ" }, "dotted.name": 1, "none": null };
        assert_eq!(value_at(&saved, "id"), Some(&Bson::Int32(7)));
        assert_eq!(value_at(&saved, "info.code"), Some(&Bson::String("GJ".to_owned())));
        // A name with a dot is a column first.
        assert_eq!(value_at(&saved, "dotted.name"), Some(&Bson::Int32(1)));
        assert_eq!(value_at(&saved, "none"), Some(&Bson::Null));
        assert_eq!(value_at(&saved, "info.city"), None);
        assert_eq!(value_at(&saved, "id.code"), None);
        assert_eq!(value_at(&saved, "missing"), None);

        // What the row gave for the column is replaced : the row belongs to the row it came with.
        let mut row = doc! { "name": "Line", "order_id": 99, "meta": "no object" };
        set_at(&mut row, "order_id", Bson::Int32(7));
        set_at(&mut row, "meta.order", Bson::Int32(7));
        set_at(&mut row, "link.of.order", Bson::Int32(7));
        assert_eq!(
            row,
            doc! { "name": "Line", "order_id": 7, "meta": { "order": 7 }, "link": { "of": { "order": 7 } } }
        );
    }

    #[test]
    fn a_row_saved_on_the_way_is_read_with_what_links_rows_whatever_the_request_selects() {
        let schema = doc! {
            "properties": {
                "id": { "__type": "number", "isPrimaryKey": true },
                "name": "string",
                "code": "string",
                "notes": { "__type": "string", "isVirtualField": true, "table": "notes", "s_columnVirtualLinker": "code" },
                "visits": [{ "__type": "number", "isVirtualField": true, "table": "visits", "s_columnVirtualLinker": "code" }],
                "address": {
                    "zone": "string",
                    "zones": { "__type": "string", "isVirtualField": true, "table": "zones", "s_columnVirtualLinker": "zone" },
                },
                "orders": { "__type": "number", "isVirtualField": true, "table": "orders" },
            },
        };
        let asked = doc! { "select": { "name": 1 }, "deep": ["orders"] };

        // A row given for a column : read whole, its key goes into the column.
        let (query, added) = query_for(&asked, Wanted::Id, Some(&schema), &[]);
        assert_eq!((query, added), (doc! { "deep": ["orders"] }, Vec::new()));

        // A row of the request : the columns its fields name to link by are read too, and taken out of the answer. (Its
        // key comes with every selection.)
        let (query, added) = query_for(&asked, Wanted::Row, Some(&schema), &[]);
        assert_eq!(query, doc! { "select": { "name": 1, "code": 1, "zone": 1 }, "deep": ["orders"] });
        assert_eq!(added, ["code", "zone"]);
        let answered = bson!({ "id": 7, "name": "Pune", "code": "PN", "zone": "W" });
        assert_eq!(without(answered.clone(), &added), bson!({ "id": 7, "name": "Pune" }));
        // What is selected already is no more added, by itself or with what is below it.
        let asked = doc! { "select": { "name": 1, "code": 1, "zone.part": 1 } };
        let (query, added) = query_for(&asked, Wanted::Row, Some(&schema), &[]);
        assert_eq!((query, added), (asked, Vec::new()));
        // A selection which leaves columns out leaves them in.
        let asked = doc! { "select": { "code": 0, "pincode": 0 } };
        let (query, added) = query_for(&asked, Wanted::Row, Some(&schema), &[]);
        assert_eq!((query, added), (doc! { "select": { "pincode": 0 } }, vec!["code".to_owned()]));
        // No selection, or no column named to link by : as asked.
        let asked = doc! { "select": Bson::Undefined };
        assert_eq!(query_for(&asked, Wanted::Row, Some(&schema), &[]), (asked.clone(), Vec::new()));
        assert_eq!(without(answered.clone(), &[]), answered);
        let asked = doc! { "select": { "name": 1 } };
        let plain = doc! { "properties": { "id": { "__type": "number", "isPrimaryKey": true }, "name": "string" } };
        assert_eq!(query_for(&asked, Wanted::Row, Some(&plain), &[]), (asked.clone(), Vec::new()));
        assert_eq!(query_for(&asked, Wanted::Row, None, &[]), (asked.clone(), Vec::new()));
        // The other columns of a key of several : the row is taken back by them when the request fails.
        let (query, added) = query_for(&asked, Wanted::Row, Some(&plain), &["user_id".to_owned()]);
        assert_eq!((query, added), (doc! { "select": { "name": 1, "user_id": 1 } }, vec!["user_id".to_owned()]));
    }

    #[test]
    fn a_row_is_named_by_every_column_of_its_key() {
        let marked = || doc! { "__type": "number", "isPrimaryKey": true };
        let members =
            doc! { "properties": { "team_id": marked(), "user_id": marked(), "role": "string", "code": "string" } };
        let others = |by: &str| other_columns(Some(&members), Some(by));
        assert_eq!(others("team_id"), ["user_id"]);
        assert_eq!(others("user_id"), ["team_id"]);
        // A row which is found by another column is found by that one, and a key of one column is the whole key.
        assert!(others("code").is_empty());
        let orders = doc! { "properties": { "id": marked(), "total": "number" } };
        assert!(other_columns(Some(&orders), Some("id")).is_empty());
        assert!(other_columns(None, Some("id")).is_empty() && other_columns(Some(&members), None).is_empty());
        let row = bson!({ "team_id": 5, "user_id": 1, "role": "x" });
        assert_eq!(values_of(&row, &others("team_id")), Some(doc! { "user_id": 1 }));
        assert_eq!(values_of(&bson!({ "team_id": 5, "user_id": null }), &others("team_id")), None);
        assert_eq!(values_of(&Bson::Null, &others("team_id")), None);
    }

    #[test]
    fn the_rows_of_an_insert_are_found_by_their_keys_in_the_order_of_the_request() {
        let column = |parent: &Option<Document>, name: &str| parent.as_ref().and_then(|row| row.get(name)).cloned();
        // Three rows written : the database gave them their ids in that order, and read them back in another one. A
        // column the selection left out of the answer is the one written ; one the database filled is the one read.
        let written = bson!([{ "name": "A", "code": "a" }, { "name": "B" }, { "name": "C", "id": 9 }]);
        let key = ["id".to_owned()];
        let found = [7, 8, 9].map(|id| Some(doc! { "id": id }));
        let read = bson!([
            { "id": 9, "name": "C", "code": "c" },
            { "id": 7, "name": "A" },
            { "id": 8, "name": "B", "code": "b" },
        ]);
        let parents = parents_of_inserted(&written, &found, &read, &key);
        assert_eq!(parents.len(), 3);
        let codes: Vec<Option<Bson>> = parents.iter().map(|parent| column(parent, "code")).collect();
        assert_eq!(codes, [Some(bson!("a")), Some(bson!("b")), Some(bson!("c"))]);
        let ids: Vec<Option<Bson>> = parents.iter().map(|parent| column(parent, "id")).collect();
        assert_eq!(ids, [Some(bson!(7)), Some(bson!(8)), Some(bson!(9))]);

        // An answer of how many rows were saved : what was written, with the key the database gave.
        let parents = parents_of_inserted(&written, &found, &Bson::Undefined, &key);
        assert_eq!(column(&parents[1], "id"), Some(bson!(8)));
        assert_eq!(column(&parents[1], "name"), Some(bson!("B")));
        // A row which nothing finds has no key, also when it came with one : the row with that key can be somebody else's.
        let found = [None, Some(doc! { "id": 8 }), None];
        let parents = parents_of_inserted(&written, &found, &read, &key);
        let ids: Vec<Option<Bson>> = parents.iter().map(|parent| column(parent, "id")).collect();
        assert_eq!(ids, [None, Some(bson!(8)), None]);
        assert_eq!(column(&parents[2], "name"), Some(bson!("C")));
        // A key of two columns : the row which has both.
        let written = bson!([{ "team_id": 5, "words": "hers" }, { "team_id": 6, "words": "hers too" }]);
        let found = [Some(doc! { "team_id": 5, "user_id": 1 }), Some(doc! { "team_id": 6, "user_id": 1 })];
        let read = bson!([
            { "team_id": 6, "user_id": 1, "n": 61 },
            { "team_id": 5, "user_id": 2, "n": 52 },
            { "team_id": 5, "user_id": 1, "n": 51 },
        ]);
        let parents = parents_of_inserted(&written, &found, &read, &["team_id".to_owned(), "user_id".to_owned()]);
        assert_eq!((column(&parents[0], "n"), column(&parents[1], "n")), (Some(bson!(51)), Some(bson!(61))));
        // One which is found by the number the database counted beside its key : its key is the one of the row which was read.
        let read = bson!([{ "id": "b", "seq": 4 }, { "id": "a", "seq": 3 }]);
        let found = [Some(doc! { "seq": 3 }), Some(doc! { "seq": 4 })];
        let parents = parents_of_inserted(&bson!([{ "n": 1 }, { "n": 2 }]), &found, &read, &key);
        assert_eq!((column(&parents[0], "id"), column(&parents[1], "id")), (Some(bson!("a")), Some(bson!("b"))));
        // One row of a table without a key : the one row read.
        let parents = parents_of_inserted(&bson!({ "name": "A" }), &[], &bson!({ "name": "A", "n": 3 }), &[]);
        assert_eq!(column(&parents[0], "n"), Some(bson!(3)));
    }

    #[test]
    fn the_row_of_an_update_is_the_one_answered() {
        assert_eq!(parent_of_changed(&Bson::Null, &bson!({ "name": "x" }), false), None);
        let answered = bson!({ "id": 7, "name": "now", "code": "c1" });
        let sent = bson!({ "code": "c2", "$inc": { "n": 1 } });
        assert_eq!(parent_of_changed(&answered, &sent, false), Some(doc! { "id": 7, "name": "now", "code": "c1" }));
        // The row as it was : what the request changed is what it is now.
        let parent = parent_of_changed(&answered, &sent, true).expect("a row");
        assert_eq!((parent.get_str("code").ok(), parent.contains_key("$inc")), (Some("c2"), false));
    }

    #[test]
    fn rows_which_can_not_be_linked_are_refused_with_what_to_name() {
        let Thrown::Errors(errors) = not_linked("items", "orders", "'orders' has no primary key") else {
            panic!("an error for the client");
        };
        assert_eq!(
            errors,
            vec![doc! {
                "field": "items",
                "message": "The rows of the virtual field 'items' can not be linked to their row of 'orders' : 'orders' has no primary key.",
                "code": status::BAD_REQUEST,
            }]
        );
    }
}

#[cfg(test)]
#[path = "nested_links_tests.rs"]
mod links_tests;
