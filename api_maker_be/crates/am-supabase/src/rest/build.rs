//! The statements PostgREST runs, from a request read by [`super::parse`] and the schema cache. What a `select` gives is
//! planned by [`super::plan`].
//!
//! Every statement gives one row of the same columns ([`Answer`]) : the total of a count, the rows of the page, the body
//! (a JSON text, or CSV), and whether rows were inserted by an upsert. The body is what PostgreSQL writes : the answer
//! is PostgREST's byte for byte.
//!
//! ```sql
//! WITH pgrst_source AS ( SELECT … FROM "public"."tasks" LEFT JOIN LATERAL ( … ) … WHERE … ORDER BY … LIMIT … )
//! SELECT <total>, pg_catalog.count(_postgrest_t), coalesce(json_agg(_postgrest_t), '[]')::text, …
//! FROM ( SELECT * FROM pgrst_source ) _postgrest_t
//! ```

use std::fmt::Write as _;

use super::error::ApiError;
use super::plan::{Planner, Source, has_aggregates, range_sql};
use super::schema::{Column, Function, Generated, Returns, SchemaCache, Table};
use super::{
    Condition, Count, Field, Join, JsonStep, Logic, Media, Nulls, Operator, OrderTerm, Prefer, Quantifier, Query,
    Resolution, Return, SelectItem, TextSearch, Value,
};
use crate::ident::{array_literal, literal, qualified, quote};

/// A statement and its values, each sent as text of no named type (PostgreSQL gives it the type of what it is
/// compared with, as it does for PostgREST's values).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Statement {
    /// The SQL.
    pub sql: String,
    /// `$1`, `$2`… : `None` is null.
    pub values: Vec<Option<String>>,
    /// The embedded tables a filter, an order or a range names by their names while the `select` gives them aliases :
    /// (name, alias). PostgREST warns of them ([`super::location::renamed_warning`]).
    pub renamed: Vec<(String, String)>,
    /// Of a read which asks for the planner's count : the statement whose answer says it ([`planned_rows`]), sent before this
    /// one.
    pub count_plan: Option<Box<Self>>,
}

impl Statement {
    /// The SQL with its values written into it as literals : what a log shows, and what a check by hand runs.
    #[must_use]
    pub fn inlined(&self) -> String {
        let mut sql = self.sql.clone();
        // From the last place to the first : `$12` is replaced before `$1`.
        for (at, value) in self.values.iter().enumerate().rev() {
            let written = value.as_deref().map_or_else(|| "NULL".to_owned(), literal);
            sql = sql.replace(&format!("${}", at + 1), &written);
        }
        sql
    }

    /// A value, and the place it takes.
    fn value(&mut self, text: impl Into<String>) -> String {
        self.values.push(Some(text.into()));
        format!("${}", self.values.len())
    }
}

/// The columns of the row every statement gives, in order.
pub mod answer {
    /// The total of rows a count found (`Prefer: count=exact` ; `count=estimated` : one more than a page may have at most),
    /// else null.
    pub const TOTAL: usize = 0;
    /// The rows of the page.
    pub const PAGE: usize = 1;
    /// The body.
    pub const BODY: usize = 2;
    /// `response.headers` a function set.
    pub const HEADERS: usize = 3;
    /// `response.status` a function set.
    pub const STATUS: usize = 4;
    /// For an upsert which merges : how many of the rows were inserted.
    pub const INSERTED: usize = 5;
    /// For an insert with `return=headers-only` : the key of each row written, as a JSON list of lists of texts.
    pub const LOCATION: usize = 6;
}

/// What a request runs as : the settings of its transaction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Session<'a> {
    /// The role : `anon`, `authenticated`, `service_role`.
    pub role: &'a str,
    /// The claims of the JWT, as JSON.
    pub claims: &'a str,
    /// The method.
    pub method: &'a str,
    /// The path (`/rest/v1/tasks`).
    pub path: &'a str,
    /// The headers, as a JSON object of their names in small letters.
    pub headers: &'a str,
    /// The cookies, as a JSON object.
    pub cookies: &'a str,
    /// The `search_path` : the schema of the request, then the extra ones of the settings.
    pub search_path: &'a [String],
    /// The settings of the role ([`SchemaCache::settings_of`]) : its time limits.
    pub limits: &'a [(&'a str, &'a str)],
    /// `Prefer: timezone=` : the time zone of the transaction, as given.
    pub timezone: Option<&'a str>,
}

/// The statement which sets up the transaction of a request, as PostgREST does : the role, the claims of the JWT (which
/// `auth.uid()` and `auth.jwt()` read), the method, path, headers and cookies, the search path, the settings of the role.
#[must_use]
pub fn settings(session: &Session<'_>) -> Statement {
    let mut statement = Statement::default();
    let search_path = session.search_path.iter().map(|schema| quote(schema)).collect::<Vec<_>>().join(", ");
    let parts = [
        ("search_path", search_path),
        ("role", session.role.to_owned()),
        ("request.jwt.claims", session.claims.to_owned()),
        ("request.method", session.method.to_owned()),
        ("request.path", session.path.to_owned()),
        ("request.headers", session.headers.to_owned()),
        ("request.cookies", session.cookies.to_owned()),
    ];
    let mut sql = String::from("SELECT ");
    let limits = session.limits.iter().map(|(name, value)| (*name, (*value).to_owned()));
    let zone = session.timezone.map(|zone| ("timezone", zone.to_owned()));
    for (at, (name, value)) in parts.into_iter().chain(limits).chain(zone).enumerate() {
        if at > 0 {
            sql.push_str(", ");
        }
        let place = statement.value(value);
        let _ = write!(sql, "pg_catalog.set_config({}, {place}, true)", literal(name));
    }
    statement.sql = sql;
    statement
}

/// What a read asks of its answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shape {
    /// The kind of body.
    pub media: Media,
    /// The total which is asked for (`Prefer: count=`).
    pub count: Option<Count>,
    /// The most rows of a page (`max_rows`), when there is a limit.
    pub max_rows: Option<u64>,
    /// Aggregate functions are allowed in the `select` (`pgrst.db_aggregates_enabled`).
    pub aggregates: bool,
}

/// A field as SQL : the column of a source, with its path into JSON. A path into a column which holds no JSON (an array,
/// a row of another table) goes into it written as JSON.
pub(super) fn field_sql(source: &Source, field: &Field) -> String {
    let mut sql = format!("{}.{}", source.reference, quote(&field.name));
    if !field.json_path.is_empty() && !source.json.contains(&field.name) {
        sql = format!("to_jsonb({sql})");
    }
    for step in &field.json_path {
        let (arrow, key) = match step {
            JsonStep::Arrow(key) => ("->", key),
            JsonStep::DoubleArrow(key) => ("->>", key),
        };
        sql.push_str(arrow);
        if key.parse::<i64>().is_ok() {
            sql.push_str(key);
        } else {
            sql.push_str(&literal(key));
        }
    }
    sql
}

/// The direction of an order term as SQL, after what it orders by : ` DESC NULLS LAST`.
pub(super) fn direction_sql(term: &OrderTerm) -> String {
    let direction = match term.descending {
        Some(true) => " DESC",
        Some(false) => " ASC",
        None => "",
    };
    let nulls = match term.nulls {
        Some(Nulls::First) => " NULLS FIRST",
        Some(Nulls::Last) => " NULLS LAST",
        None => "",
    };
    format!("{direction}{nulls}")
}

/// A condition as SQL, its values among the values of the statement.
pub(super) fn condition_sql(statement: &mut Statement, source: &Source, condition: &Condition) -> String {
    let field = field_sql(source, &condition.field);
    let one = |value: &Value| match value {
        Value::One(text) => text.clone(),
        Value::List(items) => array_literal(items.iter().map(|item| Some(item.as_str()))),
    };
    let body = match &condition.operator {
        Operator::In => {
            let place = statement.value(one(&condition.value));
            format!("{field} = ANY ({place})")
        }
        Operator::Is => {
            let word = match &condition.value {
                Value::One(word) => word.as_str(),
                Value::List(_) => "null",
            };
            match word {
                "not_null" => format!("{field} IS NOT NULL"),
                "true" => format!("{field} IS TRUE"),
                "false" => format!("{field} IS FALSE"),
                "unknown" => format!("{field} IS UNKNOWN"),
                _ => format!("{field} IS NULL"),
            }
        }
        Operator::IsDistinct => {
            let place = statement.value(one(&condition.value));
            format!("{field} IS DISTINCT FROM {place}")
        }
        Operator::Fts(search, config) => {
            let function = match search {
                TextSearch::Plain => "to_tsquery",
                TextSearch::PlainTo => "plainto_tsquery",
                TextSearch::Phrase => "phraseto_tsquery",
                TextSearch::Websearch => "websearch_to_tsquery",
            };
            let configured = config.as_ref().map(|config| statement.value(config.clone()));
            let place = statement.value(one(&condition.value));
            match configured {
                Some(config) => format!("{field} @@ {function}({config}, {place})"),
                None => format!("{field} @@ {function}({place})"),
            }
        }
        operator => {
            let symbol = match operator {
                Operator::Eq => "=",
                Operator::Neq => "<>",
                Operator::Gt => ">",
                Operator::Gte => ">=",
                Operator::Lt => "<",
                Operator::Lte => "<=",
                Operator::Like => "LIKE",
                Operator::Ilike => "ILIKE",
                Operator::Match => "~",
                Operator::Imatch => "~*",
                Operator::Cs => "@>",
                Operator::Cd => "<@",
                Operator::Ov => "&&",
                Operator::Sl => "<<",
                Operator::Sr => ">>",
                Operator::Nxr => "&<",
                Operator::Nxl => "&>",
                Operator::Adj => "-|-",
                Operator::In | Operator::Is | Operator::IsDistinct | Operator::Fts(..) => "=",
            };
            let mut text = one(&condition.value);
            // `*` is PostgREST's `%` in patterns.
            if matches!(operator, Operator::Like | Operator::Ilike) {
                text = text.replace('*', "%");
            }
            match condition.quantifier {
                Some(quantifier) => {
                    let place = statement.value(text);
                    let word = if quantifier == Quantifier::Any { "ANY" } else { "ALL" };
                    format!("{field} {symbol} {word} ({place})")
                }
                None => {
                    let place = statement.value(text);
                    format!("{field} {symbol} {place}")
                }
            }
        }
    };
    if condition.negated { format!("NOT {body}") } else { body }
}

/// The body of the answer, from the rows of `_postgrest_t`.
fn body_sql(media: Media) -> &'static str {
    match media {
        Media::Object | Media::GeoJson => "coalesce((json_agg(_postgrest_t)->0)::text, 'null')",
        Media::Csv => {
            "(SELECT coalesce(string_agg(a.k, ','), '') FROM (SELECT json_object_keys(r)::text AS k FROM (SELECT row_to_json(hh) AS r FROM pgrst_source AS hh LIMIT 1) s) a) || chr(10) || coalesce(string_agg(substring(_postgrest_t::text, 2, length(_postgrest_t::text) - 2), chr(10)), '')"
        }
        Media::Json => "coalesce(json_agg(_postgrest_t), '[]')::text",
    }
}

/// An upsert counts the rows it inserts as PostgREST does, in `pgrst.inserted` : one up for each row it is asked to write
/// ([`COUNTED_UP`], in the `WHERE` of its `SELECT`), one down for each one which was there ([`COUNTED_DOWN`], in the
/// `WHERE` of its `DO UPDATE`). `xmax` would tell it of a table, not of a view.
const COUNTED_UP: &str = " WHERE pg_catalog.set_config('pgrst.inserted', (coalesce(nullif(pg_catalog.current_setting('pgrst.inserted', true), '')::int, 0) + 1)::text, true) <> '0'";
/// See [`COUNTED_UP`].
const COUNTED_DOWN: &str = " WHERE pg_catalog.set_config('pgrst.inserted', (coalesce(nullif(pg_catalog.current_setting('pgrst.inserted', true), '')::int, 0) - 1)::text, true) <> '-1'";

/// The end of every statement : the row of [`answer`], with [`answer::LOCATION`] when it is asked for.
fn finish(sql: &mut String, total: &str, body: &str, inserted: &str, source: &str, location: Option<&str>) {
    let location = location.map(|location| format!(", {location} AS location")).unwrap_or_default();
    let _ = write!(
        sql,
        " SELECT {total} AS total_result_set, pg_catalog.count(_postgrest_t) AS page_total, {body} AS body, \
         nullif(current_setting('response.headers', true), '') AS response_headers, \
         nullif(current_setting('response.status', true), '') AS response_status, {inserted} AS inserted{location} \
         FROM ( {source} ) _postgrest_t"
    );
}

/// Whether a function or a write counts its rows : `count=planned` is for reads alone, whose plan says a number.
fn is_counted(count: Option<Count>) -> bool {
    matches!(count, Some(Count::Exact | Count::Estimated))
}

/// The number of rows a plan says, from the answer of [`Statement::count_plan`] (`EXPLAIN (FORMAT JSON)`).
#[must_use]
pub fn planned_rows(plan: &str) -> Option<i64> {
    serde_json::from_str::<serde_json::Value>(plan).ok()?.pointer("/0/Plan/Plan Rows")?.as_i64()
}

/// The total a read answers. `counted` : the count of its statement ; `planned` : what the planner thinks ; `most` : the most
/// rows of a page. `count=estimated` counts no further than one row more than a page may have : from there on the planner says how
/// many there are, or the count where the planner thinks of fewer.
#[must_use]
pub fn total(count: Option<Count>, most: Option<u64>, counted: Option<i64>, planned: Option<i64>) -> Option<i64> {
    match count? {
        Count::Exact => counted,
        Count::Planned => planned,
        Count::Estimated => {
            let is_whole = counted
                .zip(most)
                .is_some_and(|(counted, most)| u64::try_from(counted).is_ok_and(|counted| counted <= most));
            if is_whole { counted } else { counted.max(planned) }
        }
    }
}

/// The statement of a read of a table or view (`GET`, `HEAD`).
///
/// # Errors
///
/// `PGRST108` for a filter, an order or a range of a table which is not embedded, `PGRST200`, `PGRST201` for an embedded
/// table which can not be joined, `PGRST123` for an aggregate which is not allowed.
pub fn read(
    cache: &SchemaCache,
    schema: &str,
    table: &Table,
    query: &Query,
    shape: Shape,
) -> Result<Statement, ApiError> {
    let mut planner = Planner::new(cache, schema, query, shape.aggregates)?;
    let root = planner.root(table, Source::of_table(table), &query.select, false)?;
    let source = planner.render(&root, shape.max_rows);
    let total = if is_counted(shape.count) {
        // An estimate counts one row more than a page may have : then there are more, and the planner says how many.
        let most = shape.max_rows.filter(|_| shape.count == Some(Count::Estimated));
        let most = most.map(|most| format!(" LIMIT {}", most.saturating_add(1))).unwrap_or_default();
        let counted = planner.count(&root);
        format!("(SELECT pg_catalog.count(*) FROM ( {counted}{most} ) _postgrest_count)")
    } else {
        "null::bigint".to_owned()
    };
    let mut sql = format!("WITH pgrst_source AS ( {source} )");
    finish(&mut sql, &total, body_sql(shape.media), "null::bigint", "SELECT * FROM pgrst_source", None);
    let mut statement = planner.statement;
    statement.sql = sql;
    if matches!(shape.count, Some(Count::Planned | Count::Estimated)) {
        // (With values of its own : the ones of the select are none of it.)
        let mut planner = Planner::new(cache, schema, query, shape.aggregates)?;
        let root = planner.root(table, Source::of_table(table), &query.select, false)?;
        let counted = planner.count(&root);
        let plan = Statement { sql: format!("EXPLAIN (FORMAT JSON) {counted}"), ..planner.statement };
        statement.count_plan = Some(Box::new(plan));
    }
    Ok(statement)
}

/// What a write is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Write {
    /// `POST` : insert (an upsert with `resolution`).
    Insert,
    /// `PATCH` : update the rows of the filters.
    Update,
    /// `PUT` : insert or replace one row, named by its primary key.
    Put,
    /// `DELETE` : delete the rows of the filters.
    Delete,
}

/// What a write is given.
#[derive(Debug, Clone, Copy)]
pub struct WriteAsked<'a> {
    /// What it is.
    pub kind: Write,
    /// The body (a JSON object or list), for an insert, an update or a put.
    pub body: Option<&'a serde_json::Value>,
    /// The text of the body as it came.
    pub body_text: &'a str,
    /// `Prefer`.
    pub prefer: &'a Prefer,
    /// The kind of body of the answer.
    pub media: Media,
    /// Aggregate functions are allowed in the `select`.
    pub aggregates: bool,
}

/// The columns a write sets : `columns=`, else the keys of the body (a list's objects must all have the same keys).
///
/// # Errors
///
/// `PGRST102` for a body which is no object nor list of objects, `PGRST204` for a column the table does not have.
pub fn written_columns(table: &Table, query: &Query, body: &serde_json::Value) -> Result<Vec<String>, ApiError> {
    let columns: Vec<String> = match (&query.columns, body) {
        (Some(columns), _) => columns.clone(),
        (None, serde_json::Value::Object(object)) => object.keys().cloned().collect(),
        (None, serde_json::Value::Array(items)) => {
            let mut keys: Option<Vec<String>> = None;
            for item in items {
                let serde_json::Value::Object(object) = item else {
                    return Err(ApiError::invalid_body("All object keys must match"));
                };
                let mut found: Vec<String> = object.keys().cloned().collect();
                found.sort();
                match &keys {
                    None => keys = Some(found),
                    Some(first) if *first != found => return Err(ApiError::invalid_body("All object keys must match")),
                    Some(_) => {}
                }
            }
            // The order of the first object.
            items
                .first()
                .and_then(serde_json::Value::as_object)
                .map(|object| object.keys().cloned().collect())
                .unwrap_or_default()
        }
        (None, _) => return Err(ApiError::invalid_body("Empty or invalid json")),
    };
    for column in &columns {
        if table.column(column).is_none() {
            return Err(ApiError::unknown_column(column, &table.name));
        }
    }
    Ok(columns)
}

/// The default of a column, as SQL : what `Prefer: missing=default` gives a key a row leaves out.
fn default_sql(table: &Table, column: &Column) -> Option<String> {
    match column.generated {
        Generated::No => column.default.clone(),
        Generated::IdentityByDefault => Some(format!(
            "nextval(pg_get_serial_sequence({}, {}))",
            literal(&qualified(&table.schema, &table.name)),
            literal(&column.name)
        )),
        Generated::IdentityAlways | Generated::Stored => None,
    }
}

/// A `PUT` writes the one row its URL names : its filters are its primary key, with the values of its body.
fn check_put(table: &Table, query: &Query, body: &serde_json::Value) -> Result<(), ApiError> {
    let level = query.level(&[]).cloned().unwrap_or_default();
    if level.limit.is_some() || level.offset.is_some() {
        return Err(ApiError::put_range());
    }
    let mut named: Vec<(&str, &str)> = Vec::new();
    for filter in &level.filters {
        match filter {
            Logic::Condition(Condition {
                negated: false,
                field,
                operator: Operator::Eq,
                quantifier: None,
                value: Value::One(value),
            }) if field.json_path.is_empty() => named.push((&field.name, value)),
            _ => return Err(ApiError::put_filters()),
        }
    }
    let names_the_key = !table.primary_key.is_empty()
        && named.len() == table.primary_key.len()
        && table.primary_key.iter().all(|key| named.iter().any(|(name, _)| name == key));
    if !names_the_key {
        return Err(ApiError::put_filters());
    }
    let row = match body {
        serde_json::Value::Array(rows) if rows.len() == 1 => &rows[0],
        other => other,
    };
    let same = named.iter().all(|(name, value)| match row.get(*name) {
        Some(serde_json::Value::String(text)) => text == value,
        // A number, a boolean : as JSON writes it.
        Some(other) => *value == format!("{other}"),
        None => false,
    });
    if same { Ok(()) } else { Err(ApiError::put_other_key()) }
}

/// The statement of a write of a table or view.
///
/// # Errors
///
/// `PGRST102` for a body which can not be written, `PGRST204` for an unknown column, `PGRST108` for a filter of a table
/// which is not embedded, `21000` for an update or a delete of every row, `PGRST105`, `PGRST114`, `PGRST115` for a `PUT`
/// which does not name its row, the errors of the embedded tables of the `select`.
pub fn write(
    cache: &SchemaCache,
    schema: &str,
    table: &Table,
    query: &Query,
    asked: &WriteAsked<'_>,
) -> Result<Statement, ApiError> {
    let mut planner = Planner::new(cache, schema, query, asked.aggregates)?;
    let target = qualified(&table.schema, &table.name);
    let represented =
        matches!(asked.prefer.return_, Some(Return::Representation)) || matches!(asked.media, Media::Object);
    let merges = asked.kind == Write::Insert && asked.prefer.resolution == Some(Resolution::MergeDuplicates);
    let mut returning = if represented { format!("{target}.*") } else { "1".to_owned() };
    let counts = merges || asked.kind == Write::Put;
    // `return=headers-only` : the key of the row written says where it is (`Location`).
    let located = asked.kind == Write::Insert
        && asked.prefer.return_ == Some(Return::HeadersOnly)
        && !represented
        && !table.primary_key.is_empty();
    if located {
        for column in &table.primary_key {
            let _ = write!(returning, ", {target}.{}", quote(column));
        }
    }
    let location = located.then(|| {
        let key = table
            .primary_key
            .iter()
            .map(|column| format!("_postgrest_t.{}::text", quote(column)))
            .collect::<Vec<_>>()
            .join(", ");
        format!("pg_catalog.json_agg(pg_catalog.json_build_array({key}))::text")
    });
    let mutation = match asked.kind {
        Write::Insert | Write::Put => {
            let body = asked.body.ok_or_else(|| ApiError::invalid_body("Empty or invalid json"))?;
            if asked.kind == Write::Put {
                check_put(table, query, body)?;
            }
            let columns = written_columns(table, query, body)?;
            let payload = planner.statement.value(asked.body_text.to_owned());
            let list = columns.iter().map(|column| quote(column)).collect::<Vec<_>>().join(", ");
            let picked =
                columns.iter().map(|column| format!("pgrst_body.{}", quote(column))).collect::<Vec<_>>().join(", ");
            let as_list = "CASE WHEN json_typeof(pgrst_payload.json_data) = 'array' THEN pgrst_payload.json_data ELSE json_build_array(pgrst_payload.json_data) END";
            // `missing=default` : a key a row leaves out takes the default of its column, worked out for each row.
            let defaults: Vec<String> = if asked.prefer.missing_default {
                columns
                    .iter()
                    .filter_map(|name| table.column(name))
                    .filter_map(|column| {
                        default_sql(table, column).map(|sql| format!("{}, {sql}", literal(&column.name)))
                    })
                    .collect()
            } else {
                Vec::new()
            };
            let rows = if defaults.is_empty() {
                format!("json_populate_recordset(null::{target}, {as_list}) AS _")
            } else {
                format!(
                    "json_populate_recordset(null::{target}, (SELECT coalesce(json_agg(jsonb_build_object({}) || pgrst_row::jsonb), '[]') FROM json_array_elements({as_list}) AS pgrst_row)) AS _",
                    defaults.join(", ")
                )
            };
            let mut sql = if columns.is_empty() {
                format!(
                    "INSERT INTO {target} SELECT FROM (SELECT {payload}::json AS json_data) pgrst_payload, LATERAL (SELECT FROM {rows}) pgrst_body"
                )
            } else {
                let source_columns = columns.iter().map(|column| quote(column)).collect::<Vec<_>>().join(", ");
                format!(
                    "INSERT INTO {target}({list}) SELECT {picked} FROM (SELECT {payload}::json AS json_data) pgrst_payload, LATERAL (SELECT {source_columns} FROM {rows}) pgrst_body"
                )
            };
            if counts {
                sql.push_str(COUNTED_UP);
            }
            let conflict = match asked.kind {
                Write::Put => Some(table.primary_key.clone()),
                _ => asked
                    .prefer
                    .resolution
                    .map(|_| query.on_conflict.clone().unwrap_or_else(|| table.primary_key.clone())),
            };
            if let Some(conflict) = conflict {
                let on = conflict.iter().map(|column| quote(column)).collect::<Vec<_>>().join(", ");
                let ignores =
                    asked.kind == Write::Insert && asked.prefer.resolution == Some(Resolution::IgnoreDuplicates);
                if ignores || columns.is_empty() {
                    let _ = write!(sql, " ON CONFLICT({on}) DO NOTHING");
                } else {
                    let set = columns
                        .iter()
                        .map(|column| format!("{} = EXCLUDED.{}", quote(column), quote(column)))
                        .collect::<Vec<_>>()
                        .join(", ");
                    let down = if counts { COUNTED_DOWN } else { "" };
                    let _ = write!(sql, " ON CONFLICT({on}) DO UPDATE SET {set}{down}");
                }
            }
            let _ = write!(sql, " RETURNING {returning}");
            sql
        }
        Write::Update => {
            let body = asked.body.ok_or_else(|| ApiError::invalid_body("Empty or invalid json"))?;
            let columns = written_columns(table, query, body)?;
            if columns.is_empty() {
                // Nothing to set : no row changes, as PostgREST answers it.
                format!("SELECT {returning} FROM {target} WHERE FALSE")
            } else {
                let conditions = planner.filters(table);
                if conditions.is_empty() {
                    return Err(ApiError::needs_a_filter("UPDATE"));
                }
                let filter = format!(" WHERE {}", conditions.join(" AND "));
                let payload = planner.statement.value(asked.body_text.to_owned());
                let set = columns
                    .iter()
                    .map(|column| format!("{} = pgrst_body.{}", quote(column), quote(column)))
                    .collect::<Vec<_>>()
                    .join(", ");
                let source_columns = columns.iter().map(|column| quote(column)).collect::<Vec<_>>().join(", ");
                format!(
                    "UPDATE {target} SET {set} FROM (SELECT {payload}::json AS json_data) pgrst_payload, LATERAL (SELECT {source_columns} FROM json_populate_record(null::{target}, pgrst_payload.json_data) AS _) pgrst_body{filter} RETURNING {returning}"
                )
            }
        }
        Write::Delete => {
            let conditions = planner.filters(table);
            if conditions.is_empty() {
                return Err(ApiError::needs_a_filter("DELETE"));
            }
            format!("DELETE FROM {target} WHERE {} RETURNING {returning}", conditions.join(" AND "))
        }
    };
    let inserted =
        if counts { "nullif(pg_catalog.current_setting('pgrst.inserted', true), '')::int" } else { "null::bigint" };
    let total =
        if is_counted(asked.prefer.count) { "(SELECT pg_catalog.count(*) FROM pgrst_source)" } else { "null::bigint" };
    let mut sql = format!("WITH pgrst_source AS ( {mutation} )");
    if represented {
        // The rows written, read as a read of the table reads them : the select, its embedded tables, the order. The
        // filters are the ones of the write : the rows read back are all the written ones.
        let root = planner.root(table, Source::named("pgrst_source", &table.name, table), &query.select, true)?;
        let projection = planner.render(&root.of_every_row(), None);
        finish(&mut sql, total, body_sql(asked.media), inserted, &projection, None);
    } else {
        finish(&mut sql, total, "''", inserted, "SELECT * FROM pgrst_source", location.as_deref());
    }
    let mut statement = planner.statement;
    statement.sql = sql;
    Ok(statement)
}

/// The function a call names : the one of its name whose arguments are the ones given (by name, the ones with a
/// default may be left out), or the one with a single unnamed `json`/`jsonb` argument. PostgREST's `findProc`.
///
/// # Errors
///
/// `PGRST202` when none fits, `PGRST203` when several do.
pub fn function<'a>(
    cache: &'a SchemaCache,
    schema: &str,
    name: &str,
    given: &[String],
) -> Result<&'a Function, ApiError> {
    resolve(cache, schema, name, given, true)
}

/// [`function`] for a call by `GET` or `HEAD` : PostgREST then tries no function of a single unnamed `json`/`jsonb`
/// argument (such a function takes a body), and its `PGRST202` does not name one.
///
/// # Errors
///
/// As [`function`].
pub fn function_by_get<'a>(
    cache: &'a SchemaCache,
    schema: &str,
    name: &str,
    given: &[String],
) -> Result<&'a Function, ApiError> {
    resolve(cache, schema, name, given, false)
}

/// [`function`] and [`function_by_get`] : `posted` for a call which sends its arguments in a body.
fn resolve<'a>(
    cache: &'a SchemaCache,
    schema: &str,
    name: &str,
    given: &[String],
    posted: bool,
) -> Result<&'a Function, ApiError> {
    let candidates: Vec<&Function> = cache.functions_named(schema, name).collect();
    let json_argument = |function: &Function| {
        function.arguments.len() == 1
            && cache
                .type_of(function.arguments[0].type_oid)
                .is_some_and(|found| matches!(found.name.as_str(), "json" | "jsonb"))
    };
    let fits = |function: &Function| -> bool {
        let all_given_known =
            given.iter().all(|asked| function.arguments.iter().any(|argument| argument.name == *asked));
        let all_required_given = function
            .arguments
            .iter()
            .filter(|argument| !argument.has_default)
            .all(|argument| given.contains(&argument.name));
        (all_given_known && all_required_given)
            || (posted && json_argument(function) && function.arguments[0].name.is_empty())
    };
    let found: Vec<&Function> = candidates.iter().copied().filter(|function| fits(function)).collect();
    match found.as_slice() {
        [only] => Ok(only),
        [] => {
            // As PostgREST says it : `public.f(a, b)`, or `public.f without parameters`.
            let listed = if given.is_empty() { " without parameters".to_owned() } else { format!("({})", given.join(", ")) };
            let parameters = if given.is_empty() {
                "without parameters".to_owned()
            } else {
                format!("with parameter{} {}", if given.len() == 1 { "" } else { "s" }, given.join(", "))
            };
            let or_json = if posted { " or with a single unnamed json/jsonb parameter" } else { "" };
            Err(ApiError::new(404, "PGRST202", format!("Could not find the function {schema}.{name}{listed} in the schema cache"))
                .details(format!(
                    "Searched for the function {schema}.{name} {parameters}{or_json}, but no matches were found in the schema cache."
                )))
        }
        several => Err(ApiError::new(
            300,
            "PGRST203",
            format!(
                "Could not choose the best candidate function between: {}",
                several
                    .iter()
                    .map(|function| format!(
                        "{}.{}({})",
                        function.schema,
                        function.name,
                        function
                            .arguments
                            .iter()
                            .map(|argument| format!("{} => {}", argument.name, cache.formatted(argument.type_oid)))
                            .collect::<Vec<_>>()
                            .join(", ")
                    ))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        )
        .hint("Try renaming the parameters or the function itself in the database so function overloading can be resolved")),
    }
}

/// The column which numbers the rows of a function.
const ROW_NUMBER: &str = "pgrst_row_number";

/// The statement of a call of a function (`/rpc/<name>`). `arguments_text` : the JSON object of its arguments (the body of a
/// `POST`), or, for a function of one unnamed `json` argument, the whole body. The ones of a `GET` are the ones of its query.
///
/// # Errors
///
/// The errors of the embedded tables of the `select`.
pub fn call(
    cache: &SchemaCache,
    schema: &str,
    function: &Function,
    arguments_text: &str,
    given: &[String],
    query: &Query,
    shape: Shape,
) -> Result<Statement, ApiError> {
    // The rows of a composite type which is no table of an exposed schema (made below when it is needed) : they live
    // as long as the planner which reads them.
    let made: super::schema::Table;
    let mut planner = Planner::new(cache, schema, query, shape.aggregates)?;
    let callee = qualified(&function.schema, &function.name);
    let whole_body = function.arguments.len() == 1
        && cache
            .type_of(function.arguments[0].type_oid)
            .is_some_and(|found| matches!(found.name.as_str(), "json" | "jsonb"))
        && (function.arguments[0].name.is_empty() || !given.contains(&function.arguments[0].name));
    let (args_cte, call_arguments) = if whole_body {
        let payload = planner.statement.value(arguments_text.to_owned());
        (String::new(), format!("{payload}::{}", cache.formatted(function.arguments[0].type_oid)))
    } else if !query.arguments.is_empty() {
        // A `GET` gives each argument as a text, which its type reads : a JSON one is that JSON, and the planner knows what
        // the function is asked for. The last one of a variadic function is a list of all which came under its name, of any
        // other the last one counts.
        let mut passed = Vec::new();
        for argument in &function.arguments {
            let said =
                || query.arguments.iter().filter(|(name, _)| *name == argument.name).map(|(_, value)| value.as_str());
            let Some(last) = said().next_back() else { continue };
            let value = if argument.variadic { array_literal(said().map(Some)) } else { last.to_owned() };
            let place = planner.statement.value(value);
            let variadic = if argument.variadic { "VARIADIC " } else { "" };
            passed.push(format!(
                "{variadic}{} := {place}::{}",
                quote(&argument.name),
                cache.formatted(argument.type_oid)
            ));
        }
        (String::new(), passed.join(", "))
    } else {
        let passed: Vec<&super::schema::Argument> =
            function.arguments.iter().filter(|argument| given.contains(&argument.name)).collect();
        if passed.is_empty() {
            (String::new(), String::new())
        } else {
            let payload = planner.statement.value(arguments_text.to_owned());
            let definitions = passed
                .iter()
                .map(|argument| format!("{} {}", quote(&argument.name), cache.formatted(argument.type_oid)))
                .collect::<Vec<_>>()
                .join(", ");
            let named = passed
                .iter()
                .map(|argument| {
                    let value = format!("pgrst_args.{}", quote(&argument.name));
                    if argument.variadic {
                        format!("VARIADIC {} := {value}", quote(&argument.name))
                    } else {
                        format!("{} := {value}", quote(&argument.name))
                    }
                })
                .collect::<Vec<_>>()
                .join(", ");
            (format!("pgrst_args AS (SELECT * FROM json_to_record({payload}::json) AS _({definitions})), "), named)
        }
    };
    let from_args = if args_cte.is_empty() { String::new() } else { "pgrst_args, ".to_owned() };
    let alias = quote(&function.name);
    // The rows of a function come in its own order (the nearest first, the newest first), which joining their embedded
    // tables loses where PostgreSQL hashes them : they are numbered then, and ordered by that. Their range is taken
    // before they are joined where nothing else of the request leaves rows out.
    let level = planner.root_level();
    let numbered = function.returns.is_set()
        && query.select.iter().any(|item| matches!(item, SelectItem::Embed(_)))
        && !has_aggregates(&query.select)
        && level.order.is_empty();
    let inner =
        query.select.iter().any(|item| matches!(item, SelectItem::Embed(embed) if embed.join == Some(Join::Inner)));
    let counts = is_counted(shape.count);
    let ranged = numbered && !counts && level.filters.is_empty() && !inner;
    let (rows_sql, scalar) = match &function.returns {
        Returns::Rows { .. } | Returns::Columns { .. } => {
            let mut rows = format!("SELECT {alias}.* FROM {from_args}{callee}({call_arguments}) {alias}");
            if ranged {
                rows.push_str(&range_sql(&level, shape.max_rows));
            }
            if numbered {
                rows = format!(
                    "SELECT {alias}.*, pg_catalog.row_number() OVER () AS {ROW_NUMBER} FROM ( {rows} ) {alias}"
                );
            }
            (rows, false)
        }
        // A record without columns is a value : as a relation, PostgreSQL asks for a list of its columns.
        Returns::Void | Returns::Other { .. } => (
            format!(
                "SELECT {callee}({call_arguments}) AS pgrst_scalar FROM (SELECT 1) pgrst_one{}",
                if from_args.is_empty() { String::new() } else { ", pgrst_args".to_owned() }
            ),
            true,
        ),
        Returns::Scalar { .. } => (
            format!(
                "SELECT pgrst_call.pgrst_scalar FROM {from_args}{callee}({call_arguments}) pgrst_call(pgrst_scalar)"
            ),
            true,
        ),
    };
    let set = function.returns.is_set();
    // PostgreSQL writes a function which only reads into the statement, and stops at its range : not where the rows are
    // read twice (a count), nor for a function which may write, which it runs once.
    let mut sql = format!("WITH {args_cte}pgrst_rows AS ( {rows_sql} ), ");
    if scalar {
        // A set of values has a range as rows have. As one object or as CSV each is a row of one column.
        let body = match (set, shape.media) {
            (false, _) => "coalesce((json_agg(_postgrest_t.pgrst_scalar)->0)::text, 'null')",
            (true, Media::Json) => "coalesce(json_agg(_postgrest_t.pgrst_scalar), '[]')::text",
            (true, media) => body_sql(media),
        };
        let range = if set { range_sql(&level, shape.max_rows) } else { String::new() };
        let _ = write!(sql, "pgrst_source AS ( SELECT pgrst_scalar FROM pgrst_rows{range} )");
        let total = if counts { "(SELECT pg_catalog.count(*) FROM pgrst_rows)" } else { "null::bigint" };
        finish(&mut sql, total, body, "null::bigint", "SELECT * FROM pgrst_source", None);
    } else {
        let table = match &function.returns {
            Returns::Rows { relation, type_oid, .. } => match cache.table(&relation.0, &relation.1) {
                Some(table) => table,
                // A composite type which is no table of an exposed schema : its attributes are the columns.
                None => {
                    made = cache
                        .composite_table(*type_oid)
                        .ok_or_else(|| ApiError::unknown_table(&relation.0, &relation.1))?;
                    &made
                }
            },
            Returns::Columns { columns, .. } => {
                made = cache.table_of_columns(&function.schema, &function.name, columns);
                &made
            }
            _ => return Err(ApiError::not_implemented("function result")),
        };
        // PostgreSQL names it when a request asks for a column there is not, as under PostgREST.
        let name = if matches!(function.returns, Returns::Columns { .. }) { "pgrst_call" } else { &function.name };
        let mut root = planner.root(table, Source::named("pgrst_rows", name, table), &query.select, numbered)?;
        if numbered {
            root = root.ordered_by(ROW_NUMBER);
        }
        if ranged {
            root = root.of_every_row();
        }
        let source = planner.render(&root, if ranged { None } else { shape.max_rows });
        let total = if counts {
            let counted = planner.count(&root);
            format!("(SELECT pg_catalog.count(*) FROM ( {counted} ) _postgrest_count)")
        } else {
            "null::bigint".to_owned()
        };
        let _ = write!(sql, "pgrst_source AS ( {source} )");
        let media = if set {
            shape.media
        } else if shape.media == Media::Json {
            Media::Object
        } else {
            shape.media
        };
        finish(&mut sql, &total, body_sql(media), "null::bigint", "SELECT * FROM pgrst_source", None);
    }
    let mut statement = planner.statement;
    statement.sql = sql;
    Ok(statement)
}

/// Whether a column may be written by a client : neither generated nor an identity of `generated always`.
#[must_use]
pub fn writable(column: &super::schema::Column) -> bool {
    !matches!(column.generated, Generated::Stored | Generated::IdentityAlways)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rows_of_a_composite_type_of_another_schema_are_answered() {
        // `supabase.schema('pgmq_public').rpc('read', …)` : rows of `pgmq.message_record`, a schema not exposed.
        let cache = crate::rest::schema::tests::queues_catalog();
        let given = ["queue_name".to_owned(), "sleep_seconds".to_owned(), "n".to_owned()];
        let read = function(&cache, "pgmq_public", "read", &given).expect("found");
        let statement = call(
            &cache,
            "pgmq_public",
            read,
            r#"{"queue_name":"jobs","sleep_seconds":30,"n":1}"#,
            &given,
            &crate::rest::parse::query("select=msg_id,message").expect("read"),
            Shape { media: Media::Json, count: None, max_rows: None, aggregates: false },
        )
        .expect("built");
        assert!(statement.sql.contains("\"pgmq_public\".\"read\"("), "{}", statement.sql);
        assert!(
            statement.sql.contains("SELECT \"read\".\"msg_id\", \"read\".\"message\" FROM pgrst_rows AS \"read\""),
            "the columns asked of the rows : {}",
            statement.sql
        );
        // Without the type's attributes (a type the catalog did not describe) : PostgREST's PGRST205, as before.
        let mut unknown = cache.clone();
        unknown.types.remove(&9001);
        let read = function(&unknown, "pgmq_public", "read", &given).expect("found");
        let refused = call(
            &unknown,
            "pgmq_public",
            read,
            "{}",
            &given,
            &crate::rest::parse::query("").expect("read"),
            Shape { media: Media::Json, count: None, max_rows: None, aggregates: false },
        )
        .expect_err("refused");
        assert_eq!(refused.code, "PGRST205", "{:?}", refused.body());
    }
}
