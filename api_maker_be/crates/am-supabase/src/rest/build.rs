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

use std::borrow::Cow;
use std::fmt::Write as _;

use super::body::{Kind, Payload};
use super::error::ApiError;
use super::plan::{Node, Planner, Purpose, Source, has_aggregates, range_sql, restricted};
use super::schema::{Column, Function, Generated, Returns, SchemaCache, Table};
use super::{
    Condition, Count, Field, Join, JsonKey, JsonStep, Logic, Media, Nulls, Operator, OrderTerm, Prefer, Quantifier,
    Query, Resolution, Return, SelectItem, TextSearch, Value,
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

    /// A value, and the place it takes. It ends before its first null character, as the text PostgREST hands to the library of
    /// PostgreSQL does.
    fn value(&mut self, text: impl Into<String>) -> String {
        let mut text = text.into();
        if let Some(end) = text.find('\0') {
            text.truncate(end);
        }
        self.values.push(Some(text));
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
    /// For an insert with `return=headers-only` : the key of each row written, as a JSON list of lists of texts : the name of a
    /// column, its value, the name of the next one…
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
    /// The settings of the function which is called ([`SchemaCache::settings_of_call`]), over the ones of the role.
    pub of_function: &'a [(&'a str, &'a str)],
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
    let of_function = session.of_function.iter().map(|(name, value)| (*name, (*value).to_owned()));
    for (at, (name, value)) in parts.into_iter().chain(limits).chain(zone).chain(of_function).enumerate() {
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
/// a row of another table), or which is not known, goes into it written as JSON.
pub(super) fn field_sql(source: &Source<'_>, field: &Field) -> String {
    let sql = format!("{}.{}", source.reference, quote(&field.name));
    if field.json_path.is_empty() {
        return sql;
    }
    let holds_json =
        source.column(&field.name).is_some_and(|column| matches!(column.data_type.as_str(), "json" | "jsonb"));
    path_sql(if holds_json { sql } else { format!("to_jsonb({sql})") }, &field.json_path)
}

/// A path into the JSON of an expression.
pub(super) fn path_sql(mut sql: String, path: &[JsonStep]) -> String {
    for step in path {
        let (arrow, key) = match step {
            JsonStep::Arrow(key) => ("->", key),
            JsonStep::DoubleArrow(key) => ("->>", key),
        };
        sql.push_str(arrow);
        match key {
            JsonKey::Name(name) => sql.push_str(&literal(name)),
            // (Digits, maybe with a minus : the parser takes nothing else for a place.)
            JsonKey::Place(place) => sql.push_str(place),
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

/// A condition as SQL, its values among the values of the statement. A value for a column whose type is read by a function of
/// the project's own goes through it.
pub(super) fn condition_sql(statement: &mut Statement, source: &Source<'_>, condition: &Condition) -> String {
    let field = field_sql(source, &condition.field);
    let of_text = source.of_text(&condition.field.name);
    let read = |place: String| of_text.map_or_else(|| place.clone(), |function| format!("{function}({place}::text)"));
    let one = |value: &Value| match value {
        Value::One(text) => text.clone(),
        Value::List(items) => array_literal(items.iter().map(|item| Some(item.as_str()))),
    };
    let body = match &condition.operator {
        Operator::In => {
            let place = statement.value(one(&condition.value));
            match of_text.filter(|_| condition.value != Value::List(Vec::new())) {
                Some(function) => format!("{field} = ANY ((SELECT {function}(unnest({place}::text[]))))"),
                None => format!("{field} = ANY ({place})"),
            }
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
            let config = configured.map(|place| format!("{place}, ")).unwrap_or_default();
            // The words of a text are made with the language which is asked for, not with the one of the database.
            let is_text = source.column(&condition.field.name).is_some_and(|column| !source.holds_words(column));
            let words = if is_text { format!("to_tsvector({config}{field})") } else { field };
            let place = statement.value(one(&condition.value));
            format!("{words} @@ {function}({config}{place})")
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
            let text = one(&condition.value);
            // `*` is PostgREST's `%` in patterns, which are texts whatever the column is.
            let value = if matches!(operator, Operator::Like | Operator::Ilike) {
                statement.value(text.replace('*', "%"))
            } else {
                read(statement.value(text))
            };
            match condition.quantifier {
                Some(Quantifier::Any) => format!("{field} {symbol} ANY({value})"),
                Some(Quantifier::All) => format!("{field} {symbol} ALL({value})"),
                None => format!("{field} {symbol} {value}"),
            }
        }
    };
    if condition.negated { format!("NOT {body}") } else { body }
}

/// The body of the answer, from the rows of `_postgrest_t`.
fn body_sql(cache: &SchemaCache, media: Media) -> Cow<'static, str> {
    Cow::Borrowed(match media {
        Media::Json => "coalesce(json_agg(_postgrest_t), '[]')::text",
        Media::JsonWithoutNulls => "coalesce(json_strip_nulls(json_agg(_postgrest_t)), '[]')::text",
        Media::Object => "coalesce((json_agg(_postgrest_t)->0)::text, 'null')",
        Media::ObjectWithoutNulls => "coalesce(json_strip_nulls(json_agg(_postgrest_t)->0)::text, 'null')",
        Media::Csv => {
            "(SELECT coalesce(string_agg(a.k, ','), '') FROM (SELECT json_object_keys(r)::text AS k FROM (SELECT row_to_json(hh) AS r FROM pgrst_source AS hh LIMIT 1) s) a) || chr(10) || coalesce(string_agg(substring(_postgrest_t::text, 2, length(_postgrest_t::text) - 2), chr(10)), '')"
        }
        // (PostGIS writes the features : a database without it says that there is no such function.)
        Media::GeoJson => {
            "json_build_object('type', 'FeatureCollection', 'features', coalesce(json_agg(ST_AsGeoJSON(_postgrest_t)::json), '[]'))::text"
        }
        Media::Custom(at) => {
            let Some(handler) = cache.handler(at) else { return Cow::Borrowed("NULL::text") };
            let row = match &handler.of {
                Some((schema, table)) => format!("_postgrest_t::{}", qualified(schema, table)),
                None => "_postgrest_t".to_owned(),
            };
            return Cow::Owned(format!("{}({row})", qualified(&handler.function.0, &handler.function.1)));
        }
    })
}

/// An upsert counts the rows it inserts as PostgREST does, in `pgrst.inserted` : one up for each row it is asked to write
/// ([`COUNTED_UP`], in the `WHERE` of its `SELECT`), one down for each one which was there ([`COUNTED_DOWN`], in the
/// `WHERE` of its `DO UPDATE`). `xmax` would tell it of a table, not of a view.
const COUNTED_UP: &str = " WHERE pg_catalog.set_config('pgrst.inserted', (coalesce(nullif(pg_catalog.current_setting('pgrst.inserted', true), '')::int, 0) + 1)::text, true) <> '0'";
/// See [`COUNTED_UP`].
const COUNTED_DOWN: &str = " WHERE pg_catalog.set_config('pgrst.inserted', (coalesce(nullif(pg_catalog.current_setting('pgrst.inserted', true), '')::int, 0) - 1)::text, true) <> '-1'";

/// The end of every statement : the row of [`answer`], with [`answer::LOCATION`] when it is asked for.
fn finish(sql: &mut String, total: &str, body: &str, inserted: &str, source: &str, location: Option<&str>) {
    finish_of(sql, total, ROWS_OF_THE_PAGE, body, inserted, source, location);
}

/// The rows of the page, as SQL.
const ROWS_OF_THE_PAGE: &str = "pg_catalog.count(_postgrest_t)";

/// The total of the rows of a request, as SQL, and the part of its statement which counts them. (A part of its own : beside the
/// rows of the answer, a key of theirs which is named like the table would stand for the table.) `page` : what the rows of
/// the page are said to be, which are all of them where nothing is left out. `most` : the estimate of a read counts no
/// further than one row more than a page may have : then there are more, and the planner says how many. (The one of a call
/// counts them all : a function has no plan.)
fn total_of<'a>(
    planner: &mut Planner<'a>,
    root: &Node<'a>,
    shape: Shape,
    page: &str,
    most: Option<u64>,
) -> (String, String) {
    if !is_counted(shape.count) {
        return (String::new(), "null::bigint".to_owned());
    }
    if shape.max_rows.is_none() && !root.has_a_range() {
        return (String::new(), page.to_owned());
    }
    let most = most.filter(|_| shape.count == Some(Count::Estimated));
    let most = most.map(|most| format!(" LIMIT {}", most.saturating_add(1))).unwrap_or_default();
    let counted = planner.count(root);
    let part = format!(", pgrst_source_count AS ( {counted}{most} )");
    (part, "(SELECT pg_catalog.count(*) FROM pgrst_source_count)".to_owned())
}

/// [`finish`] with what the rows of the page are said to be (`page`).
fn finish_of(
    sql: &mut String,
    total: &str,
    page: &str,
    body: &str,
    inserted: &str,
    source: &str,
    location: Option<&str>,
) {
    let location = location.map(|location| format!(", {location} AS location")).unwrap_or_default();
    let _ = write!(
        sql,
        " SELECT {total} AS total_result_set, {page} AS page_total, {body} AS body, \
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
    let purpose = Purpose { writes: false, aggregates: shape.aggregates, most: shape.max_rows };
    let mut planner = Planner::new(cache, schema, query, purpose)?;
    let root = planner.root(table, Source::of_table(cache, table), &query.select, false)?;
    let source = planner.render(&root);
    let (counted, total) = total_of(&mut planner, &root, shape, ROWS_OF_THE_PAGE, shape.max_rows);
    let mut sql = format!("WITH pgrst_source AS ( {source} ){counted}");
    finish(&mut sql, &total, &body_sql(cache, shape.media), "null::bigint", "SELECT * FROM pgrst_source", None);
    let mut statement = planner.statement;
    statement.sql = sql;
    if matches!(shape.count, Some(Count::Planned | Count::Estimated)) {
        // (With values of its own : the ones of the select are none of it.)
        let mut planner = Planner::new(cache, schema, query, purpose)?;
        let root = planner.root(table, Source::of_table(cache, table), &query.select, false)?;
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
    /// What it is given, for an insert, an update or a put.
    pub payload: Option<&'a Payload>,
    /// `Prefer`.
    pub prefer: &'a Prefer,
    /// The kind of body of the answer.
    pub media: Media,
    /// Aggregate functions are allowed in the `select`.
    pub aggregates: bool,
}

/// The default of a column, as SQL : what `Prefer: missing=default` gives a key a row leaves out.
fn default_sql(table: &Table, column: &Column) -> Option<String> {
    match column.generated {
        Generated::No => column.default.clone().or_else(|| column.type_default.clone()),
        Generated::IdentityByDefault => Some(format!(
            "nextval(pg_get_serial_sequence({}, {}))",
            literal(&qualified(&table.schema, &table.name)),
            literal(&column.name)
        )),
        Generated::IdentityAlways | Generated::Stored => None,
    }
}

/// What the rows of a JSON body are read with : a column, or an argument of a function.
struct Taken {
    name: String,
    /// The type it is read as.
    kind: String,
    /// The function which makes its value of that.
    made_by: Option<String>,
    /// What it is when a row leaves it out.
    default: Option<String>,
}

/// The columns a write sets, or `PGRST204` for one the table does not have.
fn taken_columns(cache: &SchemaCache, table: &Table, payload: &Payload) -> Result<Vec<Taken>, ApiError> {
    payload
        .names
        .iter()
        .map(|name| {
            let column = table.column(name).ok_or_else(|| ApiError::unknown_column(name, &table.name))?;
            let made_by = cache.representation(column).and_then(|known| known.from_json.clone());
            let kind = if made_by.is_some() { "json".to_owned() } else { column.data_type.clone() };
            Ok(Taken { name: name.clone(), kind, made_by, default: default_sql(table, column) })
        })
        .collect()
}

/// `FROM (…) pgrst_payload, LATERAL (…) pgrst_body` : the rows of a JSON body. `one` : the first one only ; `with_defaults` : a name
/// a row leaves out has its default, worked out for each row.
fn rows_of(statement: &mut Statement, text: &str, taken: &[Taken], one: bool, with_defaults: bool) -> String {
    let is_object = text.trim_start_matches([' ', '\t', '\n', '\r']).starts_with('{');
    let kind = if with_defaults { "jsonb" } else { "json" };
    let place = statement.value(text);
    let mut sql = format!("FROM (SELECT {place}::{kind} AS json_data) pgrst_payload, ");
    let mut data = "pgrst_payload.json_data";
    if with_defaults {
        let defaults: Vec<String> = taken
            .iter()
            .filter_map(|column| Some(format!("{}, {}", literal(&column.name), column.default.as_ref()?)))
            .collect();
        let defaults = format!("jsonb_build_object({})", defaults.join(", "));
        let made = if is_object {
            format!("SELECT {defaults} || {data} AS val")
        } else {
            format!("SELECT jsonb_agg({defaults} || elem) AS val FROM jsonb_array_elements({data}) elem")
        };
        let _ = write!(sql, "LATERAL ({made}) pgrst_json_defs, ");
        data = "pgrst_json_defs.val";
    }
    let list = |parts: Vec<String>| parts.join(", ");
    let parsed = list(
        taken
            .iter()
            .map(|column| {
                let name = quote(&column.name);
                column.made_by.as_ref().map_or_else(|| name.clone(), |function| format!("{function}({name}) AS {name}"))
            })
            .collect(),
    );
    let source = match (taken.is_empty(), is_object) {
        (true, true) => "(VALUES (1)) _".to_owned(),
        (true, false) => format!("{kind}_array_elements({data}) _"),
        (false, _) => {
            let typed = list(taken.iter().map(|column| format!("{} {}", quote(&column.name), column.kind)).collect());
            let set = if is_object { "" } else { "set" };
            format!("{kind}_to_record{set}({data}) AS _({typed}){}", if one { " LIMIT 1" } else { "" })
        }
    };
    let _ = write!(sql, "LATERAL (SELECT {parsed} FROM {source}) pgrst_body");
    sql
}

/// A `PUT` writes the one row its URL names : each of its filters says the value of a column of its primary key.
fn check_put(table: &Table, query: &Query) -> Result<(), ApiError> {
    let names_a_value = |condition: &Condition| {
        !condition.negated && condition.operator == Operator::Eq && condition.quantifier.is_none()
    };
    let is_named = |key: &String| {
        query.filters.iter().any(|(path, condition)| {
            path.is_empty() && condition.field.json_path.is_empty() && condition.field.name == *key
        })
    };
    let only_the_key = query.filters.iter().all(|(path, condition)| {
        path.is_empty()
            && names_a_value(condition)
            && condition.field.json_path.is_empty()
            && table.primary_key.contains(&condition.field.name)
    });
    let names_the_key = !table.primary_key.is_empty() && only_the_key && table.primary_key.iter().all(is_named);
    if names_the_key && query.logic.is_empty() { Ok(()) } else { Err(ApiError::put_filters()) }
}

/// What a write or a call gives back of its rows : the columns the `select` names, the ones its embedded tables are joined by,
/// and the primary key of a write. (Not more : a role may be allowed to read some columns only.) `None` : all of them.
/// `known` : what the columns of the table are known to be ; then `*` is each of them, when one is shown by a function of the
/// project's own.
fn returned<'a>(
    known: Option<(&SchemaCache, &'a Table)>,
    select: &'a [SelectItem],
    joined_by: Option<Vec<&'a str>>,
    primary_key: &'a [String],
) -> Option<Vec<&'a str>> {
    const STAR: &[SelectItem] = &[SelectItem::Star];
    let mut names = joined_by?;
    let shown = known.filter(|(cache, table)| {
        table.columns.iter().any(|column| cache.representation(column).is_some_and(|own| own.to_json.is_some()))
    });
    for item in if select.is_empty() { STAR } else { select } {
        match item {
            SelectItem::Column { field, .. } | SelectItem::Aggregate { field: Some(field), .. } => {
                names.push(&field.name);
            }
            SelectItem::Star => names.extend(shown?.1.columns.iter().map(|column| column.name.as_str())),
            SelectItem::Aggregate { field: None, .. } => return None,
            SelectItem::Embed(_) => {}
        }
    }
    names.extend(primary_key.iter().map(String::as_str));
    names.sort_unstable();
    names.dedup();
    Some(names)
}

/// The columns the conditions on the rows of a request name. (One which asks whether an embedded table has rows names none.)
fn named_in<'a>(query: &'a Query, root: &Node<'_>, names: &mut Vec<&'a str>) {
    fn of<'a>(logic: &'a Logic, root: &Node<'_>, names: &mut Vec<&'a str>) {
        match logic {
            Logic::Condition(condition) if root.is_of_a_child(condition) => {}
            Logic::Condition(condition) => names.push(&condition.field.name),
            Logic::Tree { items, .. } => items.iter().for_each(|item| of(item, root, names)),
        }
    }
    let filters = query.own_filters().filter(|condition| !root.is_of_a_child(condition));
    names.extend(filters.map(|condition| condition.field.name.as_str()));
    query.logic.iter().filter(|(path, _)| path.is_empty()).for_each(|(_, logic)| of(logic, root, names));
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
    let mut planner =
        Planner::new(cache, schema, query, Purpose { writes: true, aggregates: asked.aggregates, most: None })?;
    let target = qualified(&table.schema, &table.name);
    // The rows written, read as a read of the table reads them : the select, its embedded tables, the order.
    let back = Source::named(cache, "pgrst_source", &table.name, table);
    let root = planner.root(table, back, &query.select, false)?;
    let represented = matches!(asked.prefer.return_, Some(Return::Representation));
    let merges = asked.kind == Write::Insert && asked.prefer.resolution == Some(Resolution::MergeDuplicates);
    let counts = merges || asked.kind == Write::Put;
    // `return=headers-only` : the key of the row written says where it is (`Location`).
    let headers_only = asked.prefer.return_ == Some(Return::HeadersOnly);
    let located = asked.kind == Write::Insert && headers_only && !table.primary_key.is_empty();
    let names = returned(Some((cache, table)), &query.select, root.joined_by(), &table.primary_key);
    let returning = match &names {
        _ if !represented && !headers_only => "1".to_owned(),
        None => format!("{target}.*"),
        Some(names) => names.iter().map(|name| format!("{target}.{}", quote(name))).collect::<Vec<_>>().join(", "),
    };
    let location = located.then(|| {
        // (In the order the row has them.)
        let mut key: Vec<&str> = table.primary_key.iter().map(String::as_str).collect();
        match &names {
            None => key.sort_by_key(|name| table.columns.iter().position(|column| column.name == *name)),
            Some(_) => key.sort_unstable(),
        }
        let key: Vec<String> =
            key.iter().map(|name| format!("{}, _postgrest_t.{}::text", literal(name), quote(name))).collect();
        format!("pg_catalog.json_agg(pg_catalog.json_build_array({}))::text", key.join(", "))
    });
    let no_payload = || ApiError::invalid_body("Empty or invalid json");
    let mutation = match asked.kind {
        Write::Insert | Write::Put => {
            let payload = asked.payload.ok_or_else(no_payload)?;
            if asked.kind == Write::Put {
                check_put(table, query)?;
            }
            let columns = taken_columns(cache, table, payload)?;
            let with_defaults = asked.kind == Write::Insert && asked.prefer.missing_default;
            let rows = rows_of(&mut planner.statement, &payload.text, &columns, false, with_defaults);
            let names: Vec<String> = columns.iter().map(|column| quote(&column.name)).collect();
            let picked: Vec<String> = names.iter().map(|name| format!("pgrst_body.{name}")).collect();
            let list = if names.is_empty() { String::new() } else { format!("({})", names.join(", ")) };
            let mut sql = format!("INSERT INTO {target}{list} SELECT {} {rows}", picked.join(", "));
            if counts {
                sql.push_str(COUNTED_UP);
            }
            if asked.kind == Write::Put {
                // The row of the body has to be the one the URL names : another one is not written.
                let mut body = Source::named(cache, "", "pgrst_body", table);
                body.reference = "pgrst_body".to_owned();
                for condition in planner.write_conditions(&body, query) {
                    let _ = write!(sql, " AND {condition}");
                }
            }
            let conflict = match asked.kind {
                Write::Put => Some(&table.primary_key),
                _ => asked.prefer.resolution.map(|_| query.on_conflict.as_ref().unwrap_or(&table.primary_key)),
            };
            // (A table without a key has no conflicts.)
            if let Some(conflict) = conflict.filter(|conflict| !conflict.is_empty()) {
                let on = conflict.iter().map(|column| quote(column)).collect::<Vec<_>>().join(", ");
                let ignores =
                    asked.kind == Write::Insert && asked.prefer.resolution == Some(Resolution::IgnoreDuplicates);
                if ignores || names.is_empty() {
                    let _ = write!(sql, " ON CONFLICT({on}) DO NOTHING");
                } else {
                    let set: Vec<String> = names.iter().map(|name| format!("{name} = EXCLUDED.{name}")).collect();
                    let down = if counts { COUNTED_DOWN } else { "" };
                    let _ = write!(sql, " ON CONFLICT({on}) DO UPDATE SET {}{down}", set.join(", "));
                }
            }
            let _ = write!(sql, " RETURNING {returning}");
            sql
        }
        Write::Update => {
            let payload = asked.payload.ok_or_else(no_payload)?;
            let columns = taken_columns(cache, table, payload)?;
            if columns.is_empty() {
                // Nothing to set : no row changes, as PostgREST answers it.
                format!("SELECT {returning} FROM {target} WHERE FALSE")
            } else {
                let conditions = planner.write_conditions(&Source::of_table(cache, table), query);
                if conditions.is_empty() {
                    return Err(ApiError::needs_a_filter("UPDATE"));
                }
                let rows =
                    rows_of(&mut planner.statement, &payload.text, &columns, false, asked.prefer.missing_default);
                let set: Vec<String> = columns
                    .iter()
                    .map(|column| format!("{} = pgrst_body.{}", quote(&column.name), quote(&column.name)))
                    .collect();
                format!(
                    "UPDATE {target} SET {} {rows} WHERE {} RETURNING {returning}",
                    set.join(", "),
                    conditions.join(" AND ")
                )
            }
        }
        Write::Delete => {
            let conditions = planner.write_conditions(&Source::of_table(cache, table), query);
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
        let projection = planner.render(&root);
        finish(&mut sql, total, &body_sql(cache, asked.media), inserted, &projection, None);
    } else {
        finish(&mut sql, total, "''", inserted, "SELECT * FROM pgrst_source", location.as_deref());
    }
    let mut statement = planner.statement;
    statement.sql = sql;
    Ok(statement)
}

/// The function a call by `POST` names : the one of its name whose arguments are the ones given (the ones with a default may be
/// left out), else the one with a single argument without a name whose type is the one of the body. PostgREST's `findProc`.
///
/// # Errors
///
/// `PGRST202` when none fits, `PGRST203` when several do.
pub fn function<'a>(
    cache: &'a SchemaCache,
    schema: &str,
    name: &str,
    given: &[String],
    sent: &Kind,
) -> Result<&'a Function, ApiError> {
    resolve(cache, schema, name, given, Some(sent))
}

/// [`function`] for a call by `GET` or `HEAD`, which has no body.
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
    resolve(cache, schema, name, given, None)
}

/// Whether the arguments of a function are the ones given : every one without a default, and no other than its own.
fn takes(function: &Function, given: &[String], sent: Option<&Kind>) -> bool {
    if function.arguments.is_empty() {
        return given.is_empty() && !sent.is_some_and(Kind::is_one_value);
    }
    given.iter().all(|asked| function.arguments.iter().any(|argument| argument.name == *asked))
        && function.arguments.iter().all(|argument| argument.has_default || given.contains(&argument.name))
}

/// [`function`] and [`function_by_get`] : `sent` is what the body is, for a call which has one.
fn resolve<'a>(
    cache: &'a SchemaCache,
    schema: &str,
    name: &str,
    given: &[String],
    sent: Option<&Kind>,
) -> Result<&'a Function, ApiError> {
    let candidates = cache.callable(schema, name);
    let takes_body = |function: &Function| {
        let [only] = function.arguments.as_slice() else { return false };
        let kind = cache.type_of(only.type_oid).map(|found| found.name.as_str());
        only.name.is_empty()
            && matches!(
                (sent, kind),
                (Some(Kind::Json), Some("json" | "jsonb"))
                    | (Some(Kind::Text), Some("text"))
                    | (Some(Kind::Xml), Some("xml"))
                    | (Some(Kind::Bytes), Some("bytea"))
            )
    };
    let mut found: Vec<&Function> =
        candidates.iter().copied().filter(|function| takes(function, given, sent)).collect();
    if found.is_empty() {
        found = candidates.iter().copied().filter(|function| takes_body(function)).collect();
    }
    match found.as_slice() {
        [only] => Ok(only),
        [] => Err(no_function(cache, schema, name, given, sent, &candidates)),
        several => {
            let described = |function: &&Function| {
                let arguments = function.arguments.iter();
                let arguments: Vec<String> =
                    arguments.map(|one| format!("{} => {}", one.name, cache.formatted(one.type_oid))).collect();
                format!("{}.{}({})", function.schema, function.name, arguments.join(", "))
            };
            let described: Vec<String> = several.iter().map(described).collect();
            let said = format!("Could not choose the best candidate function between: {}", described.join(", "));
            Err(ApiError::new(300, "PGRST203", said)
                .hint("Try renaming the parameters or the function itself in the database so function overloading can be resolved"))
        }
    }
}

/// `PGRST202` : no function of a name takes what is given.
fn no_function(
    cache: &SchemaCache,
    schema: &str,
    name: &str,
    given: &[String],
    sent: Option<&Kind>,
    candidates: &[&Function],
) -> ApiError {
    let mut given = given.to_vec();
    given.sort_unstable();
    given.dedup();
    let one_value = match sent {
        Some(Kind::Text) => Some("text"),
        Some(Kind::Xml) => Some("xml"),
        Some(Kind::Bytes) => Some("bytea"),
        _ => None,
    };
    // As PostgREST says it : `public.f(a, b)`, or `public.f without parameters`.
    let (listed, parameters) = if given.is_empty() {
        (" without parameters".to_owned(), " without parameters".to_owned())
    } else {
        let plural = if given.len() > 1 { "s" } else { "" };
        (format!("({})", given.join(", ")), format!(" with parameter{plural} {}", given.join(", ")))
    };
    let (listed, parameters) = match (one_value, sent) {
        (Some(kind), _) => (String::new(), format!(" with a single unnamed {kind} parameter")),
        (None, Some(Kind::Json)) => (listed, format!("{parameters} or with a single unnamed json/jsonb parameter")),
        _ => (listed, parameters),
    };
    let refused = ApiError::new(
        404,
        "PGRST202",
        format!("Could not find the function {schema}.{name}{listed} in the schema cache"),
    )
    .details(format!(
        "Searched for the function {schema}.{name}{parameters}, but no matches were found in the schema cache."
    ));
    if one_value.is_some() {
        return refused;
    }
    // A function whose name is near, or the arguments of one of this name.
    let nearest = if candidates.is_empty() {
        let mut names: Vec<String> = Vec::new();
        for function in cache.functions.iter().filter(|function| function.schema == schema && function.callable) {
            if names.last() != Some(&function.name) {
                names.push(function.name.clone());
            }
        }
        super::hints::nearest(&names, name, 0.75)
    } else {
        let in_brackets = |mut names: Vec<String>| {
            names.sort_unstable();
            format!("({})", names.join(", "))
        };
        let ways: Vec<String> = candidates
            .iter()
            .map(|function| in_brackets(function.arguments.iter().map(|one| one.name.clone()).collect()))
            .collect();
        super::hints::nearest(&ways, &in_brackets(given), super::hints::LEAST).map(|way| format!("{name}{way}"))
    };
    match nearest {
        Some(nearest) => refused.hint(format!("Perhaps you meant to call the function {schema}.{nearest}")),
        None => refused,
    }
}

/// The column which numbers the rows of a function.
const ROW_NUMBER: &str = "pgrst_row_number";

/// The statement of a call of a function (`/rpc/<name>`). `arguments_text` : the JSON object of its arguments (the body of a
/// `POST`), or, for a function of one argument without a name, the whole body. The ones of a `GET`, which has none, and of a
/// form are the ones of the query.
///
/// # Errors
///
/// The errors of the embedded tables of the `select`.
pub fn call(
    cache: &SchemaCache,
    schema: &str,
    function: &Function,
    arguments_text: Option<&str>,
    given: &[String],
    query: &Query,
    shape: Shape,
) -> Result<Statement, ApiError> {
    // The rows of a composite type which is no table of an exposed schema (made below when it is needed) : they live
    // as long as the planner which reads them.
    let made: super::schema::Table;
    let purpose = Purpose { writes: false, aggregates: shape.aggregates, most: shape.max_rows };
    let mut planner = Planner::new(cache, schema, query, purpose)?;
    let callee = qualified(&function.schema, &function.name);
    let whole_body = match function.arguments.as_slice() {
        [only] if only.name.is_empty() => Some(only.type_oid),
        _ => None,
    };
    let (args_cte, call_arguments) = if let Some(type_oid) = whole_body {
        let value = arguments_text.map(|text| planner.statement.value(text.to_owned()));
        (String::new(), format!("{}::{}", value.as_deref().unwrap_or("NULL"), cache.argument_type(type_oid)))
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
                cache.argument_type(argument.type_oid)
            ));
        }
        (String::new(), passed.join(", "))
    } else {
        let passed: Vec<&super::schema::Argument> =
            function.arguments.iter().filter(|argument| given.contains(&argument.name)).collect();
        if passed.is_empty() {
            (String::new(), String::new())
        } else {
            let taken: Vec<Taken> = passed
                .iter()
                .map(|argument| Taken {
                    name: argument.name.clone(),
                    kind: cache.argument_type(argument.type_oid),
                    made_by: None,
                    default: None,
                })
                .collect();
            // (Of a list of objects, the first one gives the arguments.)
            let rows = rows_of(&mut planner.statement, arguments_text.unwrap_or("{}"), &taken, true, false);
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
            (format!("pgrst_args AS (SELECT pgrst_body.* {rows}), "), named)
        }
    };
    let from_args = if args_cte.is_empty() { String::new() } else { "pgrst_args, ".to_owned() };
    // The rows of a function come in its own order (the nearest first, the newest first), which joining their embedded
    // tables loses where PostgreSQL hashes them : they are numbered then, and ordered by that. Their range is taken
    // before they are joined where nothing else of the request leaves rows out.
    let level = planner.own().clone();
    let numbered = function.returns.is_set()
        && query.select.iter().any(|item| matches!(item, SelectItem::Embed(_)))
        && !has_aggregates(&query.select)
        && level.order.is_empty();
    let inner =
        query.select.iter().any(|item| matches!(item, SelectItem::Embed(embed) if embed.join == Some(Join::Inner)));
    let counts = is_counted(shape.count);
    let ranged = numbered && !counts && level.filters.is_empty() && !inner;
    // The table whose rows it gives. PostgREST names them by it (`record`, for columns the function names itself), or by the
    // function when it gives values.
    let (table, known, alias) = match &function.returns {
        Returns::Rows { relation, type_oid, .. } => match cache.table(&relation.0, &relation.1) {
            Some(table) => (table, true, relation.1.as_str()),
            // A composite type which is no table of an exposed schema : its attributes are the columns.
            None => {
                made = cache
                    .composite_table(*type_oid)
                    .ok_or_else(|| ApiError::unknown_table(&relation.0, &relation.1))?;
                (&made, false, relation.1.as_str())
            }
        },
        Returns::Columns { columns, .. } => {
            made = cache.table_of_columns(&function.schema, &function.name, columns);
            (&made, false, "record")
        }
        // A value has no columns : what a request asks of one is not there, and PostgreSQL says so.
        _ => {
            made = cache.table_of_columns(&function.schema, &function.name, &[]);
            (&made, false, function.name.as_str())
        }
    };
    let source = Source::named(cache, "pgrst_rows", alias, table);
    let source = if known { source } else { source.unknown() };
    let mut root = planner.root(table, source, &query.select, numbered)?;
    if numbered {
        root = root.ordered_by(ROW_NUMBER);
    }
    if ranged {
        root = root.of_every_row();
    }
    let (rows_sql, scalar) = match &function.returns {
        Returns::Rows { .. } | Returns::Columns { .. } => {
            // The columns which are asked for, and the ones the rows are chosen and ordered by. (PostgREST forgets the last
            // ones : an order by a column which is not selected fails there.)
            let needed =
                returned(known.then_some((cache, table)), &query.select, root.joined_by(), &[]).map(|mut names| {
                    named_in(query, &root, &mut names);
                    let ordered =
                        level.order.iter().filter(|term| term.relation.is_none()).map(|term| &term.field.name);
                    names.extend(ordered.map(String::as_str).filter(|name| table.column(name).is_some()));
                    names.sort_unstable();
                    names.dedup();
                    names.iter().map(|name| format!("pgrst_call.{}", quote(name))).collect::<Vec<_>>().join(", ")
                });
            let needed = needed.unwrap_or_else(|| "pgrst_call.*".to_owned());
            let mut rows = format!("SELECT {needed} FROM {from_args}{callee}({call_arguments}) pgrst_call");
            if ranged {
                rows.push_str(&range_sql(restricted(level.range, shape.max_rows)));
            }
            if numbered {
                rows = format!(
                    "SELECT pgrst_call.*, pg_catalog.row_number() OVER () AS {ROW_NUMBER} FROM ( {rows} ) pgrst_call"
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
    let source = planner.render(&root);
    // A function which gives one row or one value gives one, whatever the range leaves of it.
    let page = if set { ROWS_OF_THE_PAGE } else { "1::bigint" };
    let (counted, total) = total_of(&mut planner, &root, shape, page, None);
    let _ = write!(sql, "pgrst_source AS ( {source} ){counted}");
    let body: Cow<'_, str> = match (scalar, set, shape.media) {
        // One row of a function which gives one is an object, not a list of it.
        (false, false, Media::Json) => body_sql(cache, Media::Object),
        (false, false, Media::JsonWithoutNulls) => body_sql(cache, Media::ObjectWithoutNulls),
        (true, false, Media::JsonWithoutNulls | Media::ObjectWithoutNulls) => {
            "coalesce(json_strip_nulls(json_agg(_postgrest_t.pgrst_scalar)->0)::text, 'null')".into()
        }
        (true, false, Media::Json | Media::Object) => {
            "coalesce((json_agg(_postgrest_t.pgrst_scalar)->0)::text, 'null')".into()
        }
        (true, true, Media::Json) => "coalesce(json_agg(_postgrest_t.pgrst_scalar), '[]')::text".into(),
        (true, true, Media::JsonWithoutNulls) => {
            "coalesce(json_strip_nulls(json_agg(_postgrest_t.pgrst_scalar)), '[]')::text".into()
        }
        // A value of a type of the project's own : its text, or its bytes.
        (true, false, Media::Custom(at)) => {
            let named = cache.handler(at).map(|handler| qualified(&handler.function.0, &handler.function.1));
            let becomes = named.map(|named| format!("::{named}")).unwrap_or_default();
            format!("(array_agg(_postgrest_t.pgrst_scalar{becomes}))[1]").into()
        }
        (_, _, media) => body_sql(cache, media),
    };
    finish_of(&mut sql, &total, page, &body, "null::bigint", "SELECT * FROM pgrst_source", None);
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
        let read = function(&cache, "pgmq_public", "read", &given, &Kind::Json).expect("found");
        let statement = call(
            &cache,
            "pgmq_public",
            read,
            Some(r#"{"queue_name":"jobs","sleep_seconds":30,"n":1}"#),
            &given,
            &crate::rest::parse::query("select=msg_id,message").expect("read"),
            Shape { media: Media::Json, count: None, max_rows: None, aggregates: false },
        )
        .expect("built");
        assert!(statement.sql.contains("\"pgmq_public\".\"read\"("), "{}", statement.sql);
        let rows = "SELECT \"message_record\".\"msg_id\", \"message_record\".\"message\" FROM pgrst_rows AS \"message_record\"";
        assert!(statement.sql.contains(rows), "the columns asked of the rows : {}", statement.sql);
        assert!(statement.sql.contains("SELECT pgrst_call.\"message\", pgrst_call.\"msg_id\" FROM pgrst_args, "));
        // Without the type's attributes (a type the catalog did not describe) : PostgREST's PGRST205, as before.
        let mut unknown = cache.clone();
        unknown.types.remove(&9001);
        let read = function(&unknown, "pgmq_public", "read", &given, &Kind::Json).expect("found");
        let refused = call(
            &unknown,
            "pgmq_public",
            read,
            Some("{}"),
            &given,
            &crate::rest::parse::query("").expect("read"),
            Shape { media: Media::Json, count: None, max_rows: None, aggregates: false },
        )
        .expect_err("refused");
        assert_eq!(refused.code, "PGRST205", "{:?}", refused.body());
    }
}
