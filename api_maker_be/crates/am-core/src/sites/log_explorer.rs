//! The Log Explorer of the admin panel (`LogSearchUtils`, `Logs.clearUserLogs`) : the logs of the account of the
//! caller in a window of time, filtered by fields, by duration and by text, a page of rows at a time (a cursor of
//! `createdAt` and `_id`), with a histogram, the counts of the values of fields and the tiles above the table; one
//! log in full; rows for a download; and the removal of every log of an account.
//!
//! Every query is anchored on the account and the window, and every one carries a deadline. The filters a request
//! sends are mapped onto the fields the explorer knows : anything else is dropped.

use std::sync::Arc;

use bson::oid::ObjectId;
use bson::{Bson, Document, doc};
use futures_util::TryStreamExt as _;

use am_value::js::value::{is_truthy, to_number, to_text};

use crate::app::{App, collection};
use crate::consts::status;
use crate::error::Thrown;
use crate::request::ApiRequest;

/// A page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Name {
    /// `POST /api/sites/logs/explorer/query`
    Query,
    /// `GET /api/sites/logs/explorer/detail/:id`
    Detail,
    /// `POST /api/sites/logs/explorer/export`
    Export,
    /// `POST /api/sites/logs/user-logs/clear`
    ClearUserLogs,
}

impl Name {
    /// Every page catches what it throws.
    #[must_use]
    pub fn catches(self) -> bool {
        true
    }
}

/// Rows of a page, by default and at most.
const DEFAULT_PAGE_SIZE: f64 = 100.0;
const MOST_PAGE_SIZE: f64 = 200.0;
/// Rows of one download.
const MOST_EXPORT_ROWS: f64 = 20_000.0;
/// The counts of values and the averages are made of at most this many of the most recent logs.
const SAMPLE_SIZE: i64 = 20_000;
/// Values counted per field.
const TOP_VALUES: i64 = 12;
/// `total` stops counting here.
const COUNT_CAP: u64 = 100_000;
/// The deadline of every query on the logs.
const DEADLINE: std::time::Duration = std::time::Duration::from_millis(20_000);
/// The window when the request names none : the last day.
const DEFAULT_WINDOW_MILLIS: i64 = 24 * 60 * 60_000;
/// Buckets of the histogram, by default and at most.
const DEFAULT_BUCKETS: f64 = 60.0;
const MOST_BUCKETS: f64 = 200.0;
/// A call slower than this is counted as slow.
const SLOW_MILLIS: i64 = 1000;

/// The fields a filter may name (`ELogFilterField`).
const FIELDS: [&str; 16] = [
    "category",
    "requestMethod",
    "statusCode",
    "statusClass",
    "success",
    "apiIdentity",
    "systemApiName",
    "instanceName",
    "databaseName",
    "collectionName",
    "server",
    "apiUserName",
    "apiAccessType",
    "isCachedResponse",
    "hasConsoleLogs",
    "errorCode",
];

/// The fields counted when the request names none.
const DEFAULT_FACETS: [&str; 8] = [
    "category",
    "statusClass",
    "requestMethod",
    "apiIdentity",
    "instanceName",
    "server",
    "apiUserName",
    "apiAccessType",
];

/// The columns of the table : no payloads, no headers, no lines of code.
const LIST_FIELDS: [&str; 30] = [
    "_id",
    "createdAt",
    "success",
    "statusCode",
    "category",
    "requestMethod",
    "apiIdentity",
    "url",
    "executionTimeMS",
    "server",
    "instanceName",
    "databaseName",
    "collectionName",
    "instanceApiName",
    "customApiName",
    "systemApiName",
    "eventName",
    "schedulerName",
    "webSocketEventName",
    "apiVersion",
    "apiUserName",
    "apiAccessType",
    "errorMessage",
    "errorCode",
    "rowCount",
    "reqSize",
    "resSize",
    "isCachedResponse",
    "hasConsoleLogs",
    "requestId",
];

/// One error of a refusal.
fn refused(code: i32, message: impl Into<String>) -> Thrown {
    Thrown::Errors(vec![doc! { "code": code, "message": message.into() }])
}

/// Does what a page asks.
///
/// # Errors
///
/// What the page answers as errors.
pub async fn handle(
    app: &Arc<App>,
    request: &ApiRequest,
    name: Name,
    person: Option<&Document>,
) -> Result<Bson, Thrown> {
    let empty = Document::new();
    let body = match &request.body {
        Bson::Document(body) => body,
        _ => &empty,
    };
    match name {
        Name::Query => query(app, body, person).await,
        Name::Detail => detail(app, request.param("id").unwrap_or_default(), person).await,
        Name::Export => export(app, body, person).await,
        Name::ClearUserLogs => {
            // The token of the process names the account in the body; any other caller clears the logs of its own.
            let by_process =
                request.header(crate::consts::header::AUTHORIZATION).is_some_and(|token| app.is_access_token(token));
            let user = match body.get("adminId").filter(|admin| is_truthy(admin)) {
                Some(admin) if by_process => to_text(admin),
                _ => account_of(app, person).await?,
            };
            let filter = super::generic::cast_filter(super::models::Model::Logs, &doc! { "user": user })?;
            super::generic::documents(app, super::models::Model::Logs)
                .await
                .delete_many(filter)
                .await
                .map_err(crate::engine::mongo::exception)?;
            super::generic::written(app, super::models::Model::Logs).await;
            Ok(Bson::Boolean(true))
        }
    }
}

/// `resolveUserId` : the account whose logs the caller reads, from its token : its own for an administrator, the
/// one of its administrator for a developer.
async fn account_of(app: &App, person: Option<&Document>) -> Result<String, Thrown> {
    let Some(person) = person.filter(|person| person.get("_id").is_some_and(is_truthy)) else {
        return Err(refused(status::UNAUTHORIZED, "Unable to resolve the user of this request."));
    };
    let id = person.get("_id").map(to_text).unwrap_or_default();
    let kind = person.get("userType").map(to_text).unwrap_or_default();
    if kind == "ADMIN" || kind == "ROOT" {
        return Ok(id);
    }
    // `getAdminUserOfUser`
    let admin = if kind == "DEVELOPER" {
        let owner = person.get("user").cloned().unwrap_or(Bson::Null);
        let filter = super::generic::cast_filter(super::models::Model::Users, &doc! { "_id": owner })?;
        app.find_one(collection::USERS, filter).await?
    } else {
        None
    };
    match admin {
        Some(admin) => Ok(admin.get("_id").map_or(id, to_text)),
        None => {
            let name = person.get("name").map_or_else(|| "undefined".to_owned(), to_text);
            Err(Thrown::exception(format!("Admin user not found for user having name '{name}' and id '{id}'.")))
        }
    }
}

/// The collection of the logs, when the installation keeps logs.
async fn logs(app: &App) -> Result<am_internal_db::Collection<Document>, Thrown> {
    match app.logs.database(app).await {
        Some(database) => Ok(database.collection(super::models::Model::Logs.spec().collection)),
        None => Err(refused(
            status::INTERNAL_SERVER_ERROR,
            "Logs are not enabled. Ask the root user to configure the logs database.",
        )),
    }
}

/// `new Date(value).getTime()` : a number is its milliseconds, a text is read as JavaScript reads dates.
pub(crate) fn time_of(value: &Bson) -> f64 {
    match value {
        Bson::String(text) => am_value::js::date::parse(text).map_or(f64::NAN, |millis| millis as f64),
        Bson::DateTime(date) => date.timestamp_millis() as f64,
        Bson::Boolean(flag) => f64::from(u8::from(*flag)),
        Bson::Null => 0.0,
        Bson::Int32(_) | Bson::Int64(_) | Bson::Double(_) => to_number(value).trunc(),
        _ => f64::NAN,
    }
}

/// `resolveWindow` : the window of the filter, the last day when it names none or nothing sensible.
fn window(filter: &Document, now: i64) -> (i64, i64) {
    let to = match filter.get("to").filter(|to| is_truthy(to)).map(time_of) {
        Some(to) if !to.is_nan() => crate::num::whole_i64(to),
        _ => now,
    };
    let from = match filter.get("from").filter(|from| is_truthy(from)).map(time_of) {
        Some(from) if !from.is_nan() => crate::num::whole_i64(from),
        _ => to - DEFAULT_WINDOW_MILLIS,
    };
    if from >= to { (to - DEFAULT_WINDOW_MILLIS, to) } else { (from, to) }
}

/// A time as a date of BSON.
fn date(millis: i64) -> Bson {
    Bson::DateTime(bson::DateTime::from_millis(millis))
}

/// An id when the text is one (`new mongoose.Types.ObjectId(id)`), else nothing.
fn object_id(value: &Bson) -> Option<ObjectId> {
    match value {
        Bson::ObjectId(id) => Some(*id),
        Bson::String(text) if text.len() == 24 => ObjectId::parse_str(text).ok(),
        _ => None,
    }
}

/// `fieldCondition` : the condition of one clause of a filter, `None` when it says nothing.
fn field_condition(clause: &Document) -> Result<Option<Document>, Thrown> {
    let field = clause.get("field").map(to_text).unwrap_or_default();
    let values: Vec<Bson> = match clause.get("values") {
        None | Some(Bson::Null | Bson::Undefined) => Vec::new(),
        Some(Bson::Array(values)) => {
            values.iter().filter(|value| !matches!(value, Bson::Null | Bson::Undefined)).cloned().collect()
        }
        Some(_) => {
            return Err(crate::sites::instances::js_error(
                "TypeError",
                "(clause.values || []).filter is not a function",
            ));
        }
    };
    if values.is_empty() {
        return Ok(None);
    }
    let negate = clause.get("negate").is_some_and(is_truthy);
    if field == "statusClass" {
        let ranges: Vec<Bson> = values
            .iter()
            .filter_map(|value| to_text(value).chars().next().and_then(|first| first.to_digit(10)))
            .filter(|first| (1..=5).contains(first))
            .map(|first| {
                let low = i32::try_from(first).unwrap_or(0) * 100;
                Bson::Document(doc! { "statusCode": { "$gte": low, "$lt": low + 100 } })
            })
            .collect();
        if ranges.is_empty() {
            return Ok(None);
        }
        return Ok(Some(if negate {
            doc! { "$nor": ranges }
        } else {
            doc! { "$or": ranges }
        }));
    }
    if matches!(field.as_str(), "success" | "isCachedResponse" | "hasConsoleLogs") {
        let flags: Vec<Bson> = values
            .iter()
            .map(|value| {
                Bson::Boolean(
                    matches!(value, Bson::Boolean(true)) || matches!(value, Bson::String(text) if text == "true"),
                )
            })
            .collect();
        let condition = if flags.len() == 1 && flags[0] == Bson::Boolean(false) && field != "success" {
            doc! { "$ne": true }
        } else {
            doc! { "$in": flags.clone() }
        };
        let condition = if negate {
            doc! { "$nin": flags }
        } else {
            condition
        };
        return Ok(Some(doc! { field: condition }));
    }
    if field == "statusCode" {
        let numbers: Vec<Bson> =
            values.iter().map(to_number).filter(|number| !number.is_nan()).map(am_value::json5::number_value).collect();
        if numbers.is_empty() {
            return Ok(None);
        }
        return Ok(Some(
            doc! { "statusCode": if negate { doc! { "$nin": numbers } } else { doc! { "$in": numbers } } },
        ));
    }
    let texts: Vec<Bson> = values.iter().map(|value| Bson::String(to_text(value))).collect();
    Ok(Some(doc! { field: if negate { doc! { "$nin": texts } } else { doc! { "$in": texts } } }))
}

/// `RegExp.prototype.source` : a pattern as it is written between slashes, as the driver sends it.
fn regexp_source(pattern: &str) -> String {
    let mut out = String::with_capacity(pattern.len());
    let mut in_class = false;
    let mut chars = pattern.chars();
    while let Some(letter) = chars.next() {
        match letter {
            '\\' => {
                out.push('\\');
                if let Some(next) = chars.next() {
                    out.push(next);
                }
            }
            '[' => {
                in_class = true;
                out.push('[');
            }
            ']' => {
                in_class = false;
                out.push(']');
            }
            '/' if !in_class => out.push_str("\\/"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\u{2028}' => out.push_str("\\u2028"),
            '\u{2029}' => out.push_str("\\u2029"),
            other => out.push(other),
        }
    }
    out
}

/// `escapeRegex` : every character a regular expression gives a meaning to, escaped.
fn escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for letter in text.chars() {
        if ".*+?^${}()|[]\\".contains(letter) {
            out.push('\\');
        }
        out.push(letter);
    }
    out
}

/// `cursorCondition` : strictly older (or newer) than a position of `createdAt` and `_id`.
fn cursor_condition(cursor: &Document, newer: bool) -> Document {
    let created = cursor.get("createdAt").map_or(f64::NAN, time_of);
    let created = if created.is_nan() { Bson::Null } else { date(crate::num::whole_i64(created)) };
    let compare = if newer { "$gt" } else { "$lt" };
    let mut same = doc! { "createdAt": created.clone() };
    if let Some(id) = cursor.get("_id").and_then(object_id) {
        same.insert("_id", doc! { compare: id });
    }
    doc! { "$or": [{ "createdAt": { compare: created } }, same] }
}

/// `buildMatch` : the query of a filter, anchored on the account and the window.
fn build_match(user: &str, filter: &Document, from: i64, to: i64) -> Result<Document, Thrown> {
    let user_value = ObjectId::parse_str(user).map_or_else(|_| Bson::String(user.to_owned()), Bson::ObjectId);
    let mut matched = doc! { "user": user_value, "createdAt": { "$gte": date(from), "$lte": date(to) } };
    let mut and: Vec<Bson> = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    if let Some(Bson::Array(clauses)) = filter.get("fields") {
        for clause in clauses {
            let Some(clause) = clause.as_document() else { continue };
            let Some(field) = clause.get("field").filter(|field| is_truthy(field)).map(to_text) else { continue };
            if !FIELDS.contains(&field.as_str()) {
                continue;
            }
            let Some(condition) = field_condition(clause)? else { continue };
            let key = format!("{field}|{}", if clause.get("negate").is_some_and(is_truthy) { "not" } else { "is" });
            if seen.contains(&key) || condition.keys().any(|name| matched.contains_key(name)) {
                and.push(Bson::Document(condition));
            } else {
                matched.extend(condition);
            }
            seen.push(key);
        }
    }
    let number = |name: &str| filter.get(name).map_or(f64::NAN, to_number);
    let (least, most) = (number("minDurationMS"), number("maxDurationMS"));
    if !least.is_nan() || !most.is_nan() {
        let mut duration = Document::new();
        if !least.is_nan() {
            duration.insert("$gte", am_value::json5::number_value(least));
        }
        if !most.is_nan() {
            duration.insert("$lte", am_value::json5::number_value(most));
        }
        matched.insert("executionTimeMS", duration);
    }
    let text = filter.get("text").filter(|text| is_truthy(text)).map(to_text).unwrap_or_default();
    let text = am_value::js::value::trim(&text).to_owned();
    if !text.is_empty() {
        let first: String = String::from_utf16_lossy(&text.encode_utf16().take(200).collect::<Vec<u16>>());
        let pattern = am_value::js::value::js_regex(&regexp_source(&escaped(&first)), "i");
        and.push(Bson::Document(doc! { "$or": [
            { "apiIdentity": pattern.clone() }, { "url": pattern.clone() }, { "errorMessage": pattern.clone() },
            { "apiUserName": pattern }, { "requestId": &text },
        ] }));
    }
    if let Some(Bson::Document(newer)) = filter.get("newerThan")
        && newer.get("createdAt").is_some_and(is_truthy)
    {
        and.push(Bson::Document(cursor_condition(newer, true)));
    }
    if !and.is_empty() {
        matched.insert("$and", and);
    }
    Ok(matched)
}

/// `sortSpec`
fn sort_of(sort: &str) -> Document {
    match sort {
        "oldest" => doc! { "createdAt": 1, "_id": 1 },
        "slowest" => doc! { "executionTimeMS": -1, "_id": -1 },
        "fastest" => doc! { "executionTimeMS": 1, "_id": 1 },
        _ => doc! { "createdAt": -1, "_id": -1 },
    }
}

/// The filter and its window, from the body of a request.
fn filter_and_window(body: &Document, user: &str) -> Result<(Document, i64, i64), Thrown> {
    let filter = body.get_document("filter").cloned().unwrap_or_default();
    let (from, to) = window(&filter, bson::DateTime::now().timestamp_millis());
    Ok((build_match(user, &filter, from, to)?, from, to))
}

/// Rows of the logs, as `find` of mongoose reads them : the filter cast by the model of the logs.
async fn rows(
    collection: &am_internal_db::Collection<Document>,
    filter: Document,
    sort: Document,
    limit: i64,
) -> Result<Vec<Document>, Thrown> {
    let filter = super::generic::cast_filter(super::models::Model::Logs, &filter)?;
    let projection: Document = LIST_FIELDS.iter().map(|field| ((*field).to_owned(), Bson::Int32(1))).collect();
    let found = collection
        .find(filter)
        .projection(projection)
        .sort(sort)
        .limit(limit)
        .max_time(DEADLINE)
        .await
        .map_err(crate::engine::mongo::exception)?;
    found.try_collect().await.map_err(crate::engine::mongo::exception)
}

/// A pipeline on the logs, as `aggregate` sends it : as it is, with its deadline.
async fn aggregated(
    collection: &am_internal_db::Collection<Document>,
    pipeline: Vec<Document>,
) -> Result<Vec<Document>, Thrown> {
    let found = collection
        .aggregate(pipeline)
        .allow_disk_use(true)
        .max_time(DEADLINE)
        .await
        .map_err(crate::engine::mongo::exception)?;
    found.try_collect().await.map_err(crate::engine::mongo::exception)
}

/// A count which stops at the cap (`countDocuments` with `limit`).
async fn count_capped(collection: &am_internal_db::Collection<Document>, filter: Document) -> Result<u64, Thrown> {
    let filter = super::generic::cast_filter(super::models::Model::Logs, &filter)?;
    collection
        .count_documents(filter)
        .limit(COUNT_CAP)
        .max_time(DEADLINE)
        .await
        .map_err(crate::engine::mongo::exception)
}

/// A number of a document of an aggregation (`Number(doc.x || 0)`).
fn number_of(document: &Document, name: &str) -> f64 {
    document.get(name).filter(|value| is_truthy(value)).map_or(0.0, to_number)
}

/// `query` : the blocks of one screen the request asks for (`include`), made at the same time.
async fn query(app: &App, body: &Document, person: Option<&Document>) -> Result<Bson, Thrown> {
    let started = bson::DateTime::now().timestamp_millis();
    let user = account_of(app, person).await?;
    let collection = logs(app).await?;
    let (matched, from, to) = filter_and_window(body, &user)?;
    let include = body
        .get_document("include")
        .cloned()
        .unwrap_or_else(|_| doc! { "rows": true, "histogram": true, "facets": true, "summary": true });
    let asked = |name: &str| include.get(name).is_some_and(is_truthy);
    let limit = body.get("limit").map_or(f64::NAN, to_number);
    let limit = if limit.is_nan() || limit == 0.0 { DEFAULT_PAGE_SIZE } else { limit };
    let limit = crate::num::whole_i64(limit.clamp(1.0, MOST_PAGE_SIZE));
    let sort = body.get("sort").filter(|sort| is_truthy(sort)).map_or_else(|| "newest".to_owned(), to_text);
    let wants_rows = !matches!(include.get("rows"), Some(Bson::Boolean(false)));
    let (rows, histogram, facets, summary) = tokio::join!(
        async {
            if wants_rows {
                Some(page(&collection, &matched, body.get_document("cursor").ok(), &sort, limit).await)
            } else {
                None
            }
        },
        async {
            if asked("histogram") {
                Some(histogram(&collection, &matched, from, to, body.get("buckets")).await)
            } else {
                None
            }
        },
        async {
            if asked("facets") { Some(facets(&collection, &matched, body.get("facetFields")).await) } else { None }
        },
        async { if asked("summary") { Some(summary(&collection, &matched).await) } else { None } },
    );
    let mut answer = doc! { "tookMS": bson::DateTime::now().timestamp_millis() - started, "from": from, "to": to };
    if let Some(rows) = rows {
        let (rows, more, next) = rows?;
        answer.insert("rows", rows);
        answer.insert("hasMore", more);
        answer.insert("nextCursor", next.map_or(Bson::Undefined, Bson::Document));
    }
    if let Some(histogram) = histogram {
        answer.insert("histogram", histogram?);
    }
    if let Some(facets) = facets {
        answer.insert("facets", facets?);
        answer.insert("facetSampleSize", SAMPLE_SIZE);
    }
    if let Some(summary) = summary {
        answer.insert("summary", summary?);
    }
    Ok(Bson::Document(answer))
}

/// `findRows` : one page, one row more read to know whether there is a next one; the cursor of the last row kept.
async fn page(
    collection: &am_internal_db::Collection<Document>,
    matched: &Document,
    cursor: Option<&Document>,
    sort: &str,
    limit: i64,
) -> Result<(Vec<Bson>, bool, Option<Document>), Thrown> {
    let mut filter = matched.clone();
    let by_time = sort == "newest" || sort == "oldest";
    if by_time && let Some(cursor) = cursor.filter(|cursor| cursor.get("createdAt").is_some_and(is_truthy)) {
        let mut and = filter.get_array("$and").cloned().unwrap_or_default();
        and.push(Bson::Document(cursor_condition(cursor, sort == "oldest")));
        filter.insert("$and", and);
    }
    let mut found = rows(collection, filter, sort_of(sort), limit + 1).await?;
    let limit = usize::try_from(limit).unwrap_or(0);
    let more = by_time && found.len() > limit;
    found.truncate(limit);
    let next = match found.last() {
        Some(last) if more => {
            let created = last.get("createdAt").map_or(f64::NAN, time_of);
            let iso =
                if created.is_nan() { None } else { am_value::js::date::iso_string(crate::num::whole_i64(created)) };
            Some(
                doc! { "createdAt": iso.map_or(Bson::Null, Bson::String), "_id": last.get("_id").map_or_else(|| "undefined".to_owned(), to_text) },
            )
        }
        _ => None,
    };
    Ok((found.into_iter().map(Bson::Document).collect(), more, next))
}

/// `buildHistogram` : the logs of the window by buckets of time, successes and failures; the buckets without logs
/// are there too.
async fn histogram(
    collection: &am_internal_db::Collection<Document>,
    matched: &Document,
    from: i64,
    to: i64,
    asked: Option<&Bson>,
) -> Result<Bson, Thrown> {
    let asked = asked.map_or(f64::NAN, to_number).floor();
    let buckets = if asked.is_nan() || asked == 0.0 { DEFAULT_BUCKETS } else { asked }.clamp(6.0, MOST_BUCKETS);
    let span = (to - from).max(1) as f64;
    let bucket = crate::num::whole_i64((span / buckets).ceil()).max(1000);
    let pipeline = vec![
        doc! { "$match": matched.clone() },
        doc! { "$group": {
            "_id": { "$subtract": [{ "$toLong": "$createdAt" }, { "$mod": [{ "$subtract": [{ "$toLong": "$createdAt" }, from] }, bucket] }] },
            "total": { "$sum": 1 },
            "success": { "$sum": { "$cond": ["$success", 1, 0] } },
        } },
        doc! { "$sort": { "_id": 1 } },
        doc! { "$limit": crate::num::whole_i64(MOST_BUCKETS) + 1 },
    ];
    let found = aggregated(collection, pipeline).await?;
    let by_bucket: std::collections::HashMap<i64, (f64, f64)> = found
        .iter()
        .map(|group| {
            (
                crate::num::whole_i64(to_number(group.get("_id").unwrap_or(&Bson::Null))),
                (number_of(group, "total"), number_of(group, "success")),
            )
        })
        .collect();
    let mut answered = Vec::new();
    let mut at = from;
    while at <= to && answered.len() as f64 <= MOST_BUCKETS {
        let (total, success) = by_bucket.get(&at).copied().unwrap_or((0.0, 0.0));
        answered.push(Bson::Document(doc! {
            "t": at, "total": am_value::json5::number_value(total), "success": am_value::json5::number_value(success),
            "fail": am_value::json5::number_value(total - success),
        }));
        at += bucket;
    }
    Ok(Bson::Document(doc! { "buckets": answered, "bucketMS": bucket, "from": from, "to": to }))
}

/// `buildFacets` : the most frequent values of fields among the most recent logs of the filter, and of the class
/// of their status.
async fn facets(
    collection: &am_internal_db::Collection<Document>,
    matched: &Document,
    asked: Option<&Bson>,
) -> Result<Bson, Thrown> {
    let named: Vec<String> = match asked {
        Some(Bson::Array(fields)) if !fields.is_empty() => fields.iter().map(to_text).collect(),
        _ => DEFAULT_FACETS.iter().map(|field| (*field).to_owned()).collect(),
    };
    let fields: Vec<String> =
        named.into_iter().filter(|field| FIELDS.contains(&field.as_str()) && field != "statusClass").take(12).collect();
    let mut stage = Document::new();
    for field in &fields {
        stage.insert(
            field.clone(),
            vec![
                doc! { "$match": { field.clone(): { "$ne": Bson::Null } } },
                doc! { "$group": { "_id": format!("${field}"), "count": { "$sum": 1 } } },
                doc! { "$sort": { "count": -1 } },
                doc! { "$limit": TOP_VALUES },
            ],
        );
    }
    stage.insert("statusClass", vec![
        doc! { "$match": { "statusCode": { "$gte": 100 } } },
        doc! { "$group": { "_id": { "$concat": [{ "$substr": [{ "$toString": "$statusCode" }, 0, 1] }, "xx"] }, "count": { "$sum": 1 } } },
        doc! { "$sort": { "count": -1 } },
        doc! { "$limit": 6 },
    ]);
    stage.insert("__sample__", vec![doc! { "$count": "count" }]);
    let mut projection = doc! { "statusCode": 1 };
    for field in &fields {
        projection.insert(field.clone(), 1);
    }
    let pipeline = vec![
        doc! { "$match": matched.clone() },
        doc! { "$sort": { "createdAt": -1, "_id": -1 } },
        doc! { "$limit": SAMPLE_SIZE },
        doc! { "$project": projection },
        doc! { "$facet": stage },
    ];
    let found = aggregated(collection, pipeline).await?;
    let counted = found.into_iter().next().unwrap_or_default();
    let sample = counted
        .get_array("__sample__")
        .ok()
        .and_then(|sample| sample.first())
        .and_then(Bson::as_document)
        .map_or(0.0, |sample| number_of(sample, "count"));
    let sampled = sample >= SAMPLE_SIZE as f64;
    let mut answered = Vec::new();
    for field in fields.iter().map(String::as_str).chain(std::iter::once("statusClass")) {
        let values: Vec<Bson> = counted
            .get_array(field)
            .map(Vec::as_slice)
            .unwrap_or_default()
            .iter()
            .filter_map(Bson::as_document)
            .filter(|value| !matches!(value.get("_id"), None | Some(Bson::Null | Bson::Undefined)) && value.get("_id") != Some(&Bson::String(String::new())))
            .map(|value| Bson::Document(doc! { "value": value.get("_id").cloned().unwrap_or(Bson::Null), "count": value.get("count").cloned().unwrap_or(Bson::Null) }))
            .collect();
        if values.is_empty() {
            continue;
        }
        answered.push(Bson::Document(doc! { "field": field, "values": values, "sampled": sampled }));
    }
    Ok(Bson::Array(answered))
}

/// `buildSummary` : how many logs and failures (counted up to the cap), and the averages of the most recent ones.
async fn summary(collection: &am_internal_db::Collection<Document>, matched: &Document) -> Result<Bson, Thrown> {
    let pipeline = vec![
        doc! { "$match": matched.clone() },
        doc! { "$sort": { "createdAt": -1, "_id": -1 } },
        doc! { "$limit": SAMPLE_SIZE },
        doc! { "$group": {
            "_id": Bson::Null,
            "sampleCount": { "$sum": 1 },
            "durationSum": { "$sum": { "$ifNull": ["$executionTimeMS", 0] } },
            "durationCount": { "$sum": { "$cond": [{ "$gt": ["$executionTimeMS", Bson::Null] }, 1, 0] } },
            "maxDurationMS": { "$max": { "$ifNull": ["$executionTimeMS", 0] } },
            "slowCount": { "$sum": { "$cond": [{ "$gte": [{ "$ifNull": ["$executionTimeMS", 0] }, SLOW_MILLIS] }, 1, 0] } },
            "bytesIn": { "$sum": { "$ifNull": ["$reqSize", 0] } },
            "bytesOut": { "$sum": { "$ifNull": ["$resSize", 0] } },
            "rowCount": { "$sum": { "$ifNull": ["$rowCount", 0] } },
            "cacheHitCount": { "$sum": { "$cond": ["$isCachedResponse", 1, 0] } },
        } },
    ];
    let mut failed_filter = matched.clone();
    failed_filter.insert("success", false);
    let (found, total, failed) = tokio::join!(
        aggregated(collection, pipeline),
        count_capped(collection, matched.clone()),
        count_capped(collection, failed_filter)
    );
    let group = found?.into_iter().next().unwrap_or_default();
    let (total, failed) = (total? as f64, failed? as f64);
    let failed = failed.min(total);
    let durations = number_of(&group, "durationCount");
    let samples = number_of(&group, "sampleCount");
    // `Math.round`
    let round = |number: f64| (number + 0.5).floor();
    let number = am_value::json5::number_value;
    Ok(Bson::Document(doc! {
        "total": number(total),
        "totalCapped": total >= COUNT_CAP as f64,
        "successCount": number((total - failed).max(0.0)),
        "failCount": number(failed),
        "errorRate": number(if total == 0.0 { 0.0 } else { round(failed / total * 1000.0) / 10.0 }),
        "avgDurationMS": number(if durations == 0.0 { 0.0 } else { round(number_of(&group, "durationSum") / durations) }),
        "maxDurationMS": number(round(number_of(&group, "maxDurationMS"))),
        "slowCount": number(number_of(&group, "slowCount")),
        "slowThresholdMS": SLOW_MILLIS,
        "bytesIn": number(number_of(&group, "bytesIn")),
        "bytesOut": number(number_of(&group, "bytesOut")),
        "rowCount": number(number_of(&group, "rowCount")),
        "cacheHitCount": number(number_of(&group, "cacheHitCount")),
        "sampled": samples >= SAMPLE_SIZE as f64,
        "sampleSize": SAMPLE_SIZE,
    }))
}

/// `detail` : one log in full, of the account of the caller.
async fn detail(app: &App, id: &str, person: Option<&Document>) -> Result<Bson, Thrown> {
    let user = account_of(app, person).await?;
    let collection = logs(app).await?;
    let Some(id) = object_id(&Bson::String(id.to_owned())) else {
        return Err(refused(status::BAD_REQUEST, format!("'{id}' is not a valid log id.")));
    };
    let filter = super::generic::cast_filter(super::models::Model::Logs, &doc! { "_id": id, "user": user })?;
    let found = collection.find_one(filter).max_time(DEADLINE).await.map_err(crate::engine::mongo::exception)?;
    match found {
        Some(log) => Ok(Bson::Document(log)),
        None => {
            Err(refused(status::NOT_FOUND, "This log no longer exists. It may have been removed by log retention."))
        }
    }
}

/// `exportLogs` : the rows of the filter for a download, 20,000 at most.
async fn export(app: &App, body: &Document, person: Option<&Document>) -> Result<Bson, Thrown> {
    let user = account_of(app, person).await?;
    let collection = logs(app).await?;
    let (matched, _, _) = filter_and_window(body, &user)?;
    let limit = body.get("limit").map_or(f64::NAN, to_number);
    let limit = if limit.is_nan() || limit == 0.0 { MOST_EXPORT_ROWS } else { limit };
    let limit = crate::num::whole_i64(limit.clamp(1.0, MOST_EXPORT_ROWS));
    let sort = body.get("sort").filter(|sort| is_truthy(sort)).map_or_else(|| "newest".to_owned(), to_text);
    let found = rows(&collection, matched, sort_of(&sort), limit).await?;
    Ok(Bson::Array(found.into_iter().map(Bson::Document).collect()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_filter_is_the_query_the_node_backend_makes() {
        let from = 1_767_225_600_000;
        let to = from + 3_600_000;
        let filter = bson::bson!({
            "fields": [
                { "field": "statusClass", "values": ["4xx", "5", "9", null] },
                { "field": "success", "values": [false] },
                { "field": "hasConsoleLogs", "values": ["false"] },
                { "field": "statusCode", "values": ["404", "x"], "negate": true },
                { "field": "instanceName", "values": ["mongodb", 5] },
                { "field": "instanceName", "values": ["mysql_8"], "negate": true },
                { "field": "instanceName", "values": ["again"] },
                { "field": "notAField", "values": ["x"] },
                { "field": "category", "values": [] },
            ],
            "minDurationMS": "10",
            "text": "  a(b/c  ",
        });
        let made = build_match("6c0000000000000000000e01", filter.as_document().unwrap_or(&Document::new()), from, to)
            .unwrap_or_default();
        assert_eq!(
            am_value::json::to_string(&Bson::Document(made)),
            concat!(
                r#"{"user":"6c0000000000000000000e01","createdAt":{"$gte":"2026-01-01T00:00:00.000Z","$lte":"2026-01-01T01:00:00.000Z"},"#,
                r#""$or":[{"statusCode":{"$gte":400,"$lt":500}},{"statusCode":{"$gte":500,"$lt":600}}],"success":{"$in":[false]},"#,
                r#""hasConsoleLogs":{"$ne":true},"statusCode":{"$nin":[404]},"instanceName":{"$in":["mongodb","5"]},"#,
                r#""executionTimeMS":{"$gte":10},"$and":[{"instanceName":{"$nin":["mysql_8"]}},{"instanceName":{"$in":["again"]}},"#,
                r#"{"$or":[{"apiIdentity":{}},{"url":{}},{"errorMessage":{}},{"apiUserName":{}},{"requestId":"a(b/c"}]}]}"#,
            )
        );
        assert_eq!(regexp_source(&escaped("a(b/c")), r"a\(b\/c");
    }

    #[test]
    fn a_window_without_a_sensible_range_is_the_last_day() {
        let now = 1_767_225_600_000;
        assert_eq!(window(&Document::new(), now), (now - DEFAULT_WINDOW_MILLIS, now));
        assert_eq!(
            window(&doc! { "from": "2026-01-01T00:00:00Z", "to": "nonsense" }, now),
            (now - DEFAULT_WINDOW_MILLIS, now)
        );
        assert_eq!(
            window(&doc! { "from": now - 5, "to": now - 10 }, now),
            (now - 10 - DEFAULT_WINDOW_MILLIS, now - 10)
        );
        assert_eq!(window(&doc! { "from": now - 50, "to": now - 10 }, now), (now - 50, now - 10));
    }
}
