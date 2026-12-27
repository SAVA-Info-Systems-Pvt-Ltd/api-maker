//! The OpenAPI document of `/rest/v1/` : the tables, the views and the functions of a schema which the caller may use, as
//! PostgREST 16.7 describes them (OpenAPI 2.0). A program reads it to learn the tables of a project it was given the address
//! and a key of : their columns and types, which one is the key, what a column references.
//!
//! What the caller may use is asked of the database as the caller ([`TABLES`], [`FUNCTIONS`]) ; the keys and the
//! relationships come from the schema cache. The tables, and the functions, stand in the order of their names, where
//! PostgREST gives them in no order.

use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::schema::{Cardinality, SchemaCache};

/// The version of PostgREST the document says, and the one of its documentation.
const VERSION: (&str, &str) = ("16.7", "v16");

/// The statement which reads the tables of a schema the role of the transaction may use, as PostgREST shows their columns :
/// one JSON text, `$1` the schema. The types are written in full, so it runs with an empty `search_path`.
pub const TABLES: &str = r"
WITH RECURSIVE place AS (
  SELECT n.oid, obj_description(n.oid, 'pg_namespace') AS comment FROM pg_namespace n WHERE n.nspname = $1::text
),
rels AS (
  SELECT c.oid, c.relname, obj_description(c.oid, 'pg_class') AS comment
  FROM pg_class c JOIN place ON c.relnamespace = place.oid
  WHERE c.relkind IN ('v', 'r', 'm', 'f', 'p') AND NOT c.relispartition
    AND (pg_has_role(c.relowner, 'USAGE')
         OR has_table_privilege(c.oid, 'SELECT, INSERT, UPDATE, DELETE, TRUNCATE, REFERENCES, TRIGGER')
         OR has_any_column_privilege(c.oid, 'SELECT, INSERT, UPDATE, REFERENCES'))
),
cols AS (
  SELECT a.*, t.typnamespace, t.typtype, t.typbasetype, t.typnotnull, t.typdefaultbin, t.typtypmod
  FROM pg_attribute a JOIN rels r ON r.oid = a.attrelid JOIN pg_type t ON t.oid = a.atttypid
  WHERE a.attnum > 0 AND NOT a.attisdropped
),
-- What a domain is made of in the end : the domain, or the type below it.
below AS (
  SELECT DISTINCT c.atttypid AS oid, c.atttypid AS base FROM cols c
  UNION
  SELECT b.oid, t.typbasetype FROM below b JOIN pg_type t ON t.oid = b.base WHERE t.typbasetype <> 0
),
bases AS (
  SELECT b.oid, b.base, t.typnamespace FROM below b JOIN pg_type t ON t.oid = b.base WHERE t.typbasetype = 0
)
SELECT json_build_object(
  'comment', (SELECT comment FROM place),
  'tables', (SELECT coalesce(json_agg(json_build_object('name', r.relname, 'comment', r.comment, 'columns', (
      SELECT coalesce(json_agg(json_build_object(
        'name', c.attname, 'comment', col_description(c.attrelid, c.attnum),
        'nullable', NOT (c.attnotnull OR c.typtype = 'd' AND c.typnotnull),
        'type', CASE
          WHEN c.typtype = 'd' AND b.typnamespace = 'pg_catalog'::regnamespace THEN format_type(b.base, NULL)
          WHEN c.typtype <> 'd' AND c.typnamespace = 'pg_catalog'::regnamespace THEN format_type(c.atttypid, NULL)
          ELSE format_type(c.atttypid, c.atttypmod) END,
        'default', CASE
          WHEN c.typbasetype <> 0 AND d.adbin IS NULL THEN pg_get_expr(c.typdefaultbin, 0)
          WHEN c.attidentity = 'd' OR c.attgenerated = 's' THEN NULL
          ELSE pg_get_expr(d.adbin, d.adrelid) END,
        'max_length', information_schema._pg_char_max_length(
          CASE WHEN c.typtype = 'd' THEN c.typbasetype ELSE c.atttypid END,
          CASE WHEN c.typtype = 'd' THEN c.typtypmod ELSE c.atttypmod END)::int,
        'labels', (SELECT json_agg(e.enumlabel ORDER BY e.enumsortorder) FROM pg_enum e WHERE e.enumtypid = b.base)
      ) ORDER BY c.attnum), '[]')
      FROM cols c JOIN bases b ON b.oid = c.atttypid
      LEFT JOIN pg_attrdef d ON d.adrelid = c.attrelid AND d.adnum = c.attnum
      WHERE c.attrelid = r.oid)) ORDER BY r.relname), '[]') FROM rels r)
)::text AS tables
";

/// The statement which reads the functions of a schema the role of the transaction may call, as PostgREST reads them : one
/// JSON text, `$1` the schema. The types are written as the `search_path` of the request finds them.
pub const FUNCTIONS: &str = r"
WITH arguments AS (
  SELECT p.oid,
         json_agg(json_build_array(coalesce(a.name, ''), a.type::regtype::text, a.at <= p.pronargs - p.pronargdefaults,
                                   coalesce(a.mode = 'v', false)) ORDER BY a.at) AS listed,
         CASE count(*) - count(a.name)
           WHEN 0 THEN true
           WHEN 1 THEN (array_agg(a.type))[1] IN ('bytea'::regtype, 'json'::regtype, 'jsonb'::regtype, 'text'::regtype, 'xml'::regtype)
           ELSE false END AS callable
  FROM pg_proc p, unnest(p.proargnames, p.proargtypes, p.proargmodes) WITH ORDINALITY AS a (name, type, mode, at)
  WHERE a.type IS NOT NULL AND p.pronamespace = (SELECT oid FROM pg_namespace WHERE nspname = $1::text)
  GROUP BY p.oid
)
SELECT coalesce(json_agg(json_build_object('name', p.proname, 'comment', obj_description(p.oid, 'pg_proc'),
         'volatility', p.provolatile::text, 'arguments', coalesce(a.listed, '[]'::json))), '[]')::text AS functions
FROM pg_proc p LEFT JOIN arguments a ON a.oid = p.oid
WHERE p.pronamespace = (SELECT oid FROM pg_namespace WHERE nspname = $1::text)
  AND p.prokind = 'f' AND p.prorettype <> 'trigger'::regtype AND coalesce(a.callable, true)
  AND has_function_privilege(p.oid, 'execute')
";

#[derive(Debug, Deserialize)]
struct Read {
    comment: Option<String>,
    tables: Vec<ReadTable>,
}

#[derive(Debug, Deserialize)]
struct ReadTable {
    name: String,
    comment: Option<String>,
    columns: Vec<ReadColumn>,
}

#[derive(Debug, Deserialize)]
struct ReadColumn {
    name: String,
    comment: Option<String>,
    nullable: bool,
    #[serde(rename = "type")]
    kind: String,
    default: Option<String>,
    max_length: Option<i64>,
    labels: Option<Vec<String>>,
}

#[derive(Debug, Deserialize)]
struct ReadFunction {
    name: String,
    comment: Option<String>,
    volatility: String,
    /// Name, type, whether it must be given, `variadic`.
    arguments: Vec<(String, String, bool, bool)>,
}

/// Where the document says the API is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    /// `http` or `https`.
    pub scheme: String,
    /// The name of the server and its port.
    pub host: String,
    /// The path before the ones of the tables.
    pub path: String,
}

impl Place {
    /// From an address (`https://api.example.com/rest`) ; `None` when it is none.
    #[must_use]
    pub fn of_url(url: &str) -> Option<Self> {
        let (scheme, rest) = url.trim().split_once("://")?;
        let scheme = scheme.to_ascii_lowercase();
        let port = match scheme.as_str() {
            "http" => "80",
            "https" => "443",
            _ => return None,
        };
        let (name, path) = rest.split_once('/').map_or((rest, ""), |(name, path)| (name, path.trim_end_matches('/')));
        let name = name.rsplit_once('@').map_or(name, |(_, name)| name);
        if name.is_empty() {
            return None;
        }
        let has_port =
            name.rsplit_once(':').is_some_and(|(_, port)| !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()));
        Some(Self {
            scheme,
            host: if has_port { name.to_owned() } else { format!("{name}:{port}") },
            path: format!("/{path}"),
        })
    }
}

/// The type of the document for a type of PostgreSQL ; none for JSON, which may be anything.
fn type_of(kind: &str) -> Option<&'static str> {
    match kind {
        "boolean" => Some("boolean"),
        "smallint" | "integer" | "bigint" => Some("integer"),
        "numeric" | "real" | "double precision" => Some("number"),
        "json" | "jsonb" => None,
        array if array.ends_with("[]") => Some("array"),
        _ => Some("string"),
    }
}

/// The `format` of a type : the one of its numbers, else its name in PostgreSQL.
fn format_of(kind: &str) -> &str {
    match kind {
        "smallint" | "integer" => "int32",
        "bigint" => "int64",
        other => other,
    }
}

/// The type of the items of an array.
fn item_of(array: &str) -> &str {
    array.strip_suffix("[]").unwrap_or(array)
}

/// The default of a column as a value, when it is one : `'draft'::text`, `0`, `true` ; the text of an expression for a type
/// written as a text (`now()`), nothing for another one.
fn default_of(kind: &str, default: &str) -> Option<Value> {
    if type_of(kind) != Some("string") {
        return serde_json::from_str(default).ok();
    }
    let text = default.strip_suffix(&format!("::{kind}")).map_or(default, |value| value.trim_matches('\''));
    serde_json::from_str(&format!("\"{text}\"")).ok()
}

/// The first line of a comment, and what follows it (the empty lines between them left out).
fn summary_of(comment: Option<&str>) -> (Option<&str>, Option<&str>) {
    match comment {
        None => (None, None),
        Some(comment) => {
            let (first, rest) = comment.split_once('\n').unwrap_or((comment, ""));
            (Some(first), Some(rest.trim_start_matches('\n')))
        }
    }
}

fn reference(name: &str) -> Value {
    json!({ "$ref": format!("#/parameters/{name}") })
}

/// An object of the fields which are there.
fn object<const N: usize>(fields: [(&str, Option<Value>); N]) -> Value {
    Value::Object(fields.into_iter().filter_map(|(name, value)| Some((name.to_owned(), value?))).collect())
}

fn list(items: Vec<Value>) -> Option<Value> {
    (!items.is_empty()).then_some(Value::Array(items))
}

/// The column of another table of the schema a column references : the foreign key it is alone in, one to a table before
/// one to a view.
fn referenced(cache: &SchemaCache, schema: &str, table: &str, column: &str) -> Option<(String, String)> {
    let mut found: Vec<(bool, (String, String))> = cache
        .relationships_from(schema, table)
        .filter(|relationship| {
            relationship.foreign_table.0 == schema
                && matches!(relationship.cardinality, Cardinality::ManyToOne | Cardinality::OneToOne { holds: true })
        })
        .filter_map(|relationship| match relationship.columns.as_slice() {
            [(own, foreign)] if own == column => {
                let (foreign_schema, name) = &relationship.foreign_table;
                let is_view = cache.table(foreign_schema, name).is_some_and(|table| table.kind.is_view());
                Some((is_view, (name.clone(), foreign.clone())))
            }
            _ => None,
        })
        .collect();
    found.sort_by_key(|(is_view, _)| *is_view);
    found.into_iter().next().map(|(_, place)| place)
}

/// A table in `definitions`.
fn definition(cache: &SchemaCache, schema: &str, table: &ReadTable) -> Value {
    let key = cache.table(schema, &table.name).map(|table| table.primary_key.as_slice()).unwrap_or_default();
    let mut properties = Map::new();
    for column in &table.columns {
        let mut notes = Vec::new();
        if key.contains(&column.name) {
            notes.push("This is a Primary Key.<pk/>".to_owned());
        }
        if let Some((foreign, of)) = referenced(cache, schema, &table.name, &column.name) {
            notes.push(format!("This is a Foreign Key to `{foreign}.{of}`.<fk table='{foreign}' column='{of}'/>"));
        }
        let description = if notes.is_empty() {
            column.comment.clone()
        } else {
            let before = column.comment.as_ref().map(|comment| format!("{comment}\n\n")).unwrap_or_default();
            Some(format!("{before}Note:\n{}", notes.join("\n")))
        };
        let kind = type_of(&column.kind);
        properties.insert(
            column.name.clone(),
            object([
                ("default", column.default.as_deref().and_then(|default| default_of(&column.kind, default))),
                ("description", description.map(Value::from)),
                ("enum", column.labels.clone().filter(|labels| !labels.is_empty()).map(Value::from)),
                ("format", Some(Value::from(format_of(&column.kind)))),
                ("items", (kind == Some("array")).then(|| items_of(&column.kind))),
                ("maxLength", column.max_length.map(Value::from)),
                ("type", kind.map(Value::from)),
            ]),
        );
    }
    let required: Vec<Value> = table
        .columns
        .iter()
        .filter(|column| !column.nullable)
        .map(|column| Value::from(column.name.as_str()))
        .collect();
    object([
        ("description", table.comment.clone().map(Value::from)),
        ("required", list(required)),
        ("properties", (!properties.is_empty()).then_some(Value::Object(properties))),
        ("type", Some(Value::from("object"))),
    ])
}

/// The items of an array : their type, when it is known.
fn items_of(array: &str) -> Value {
    object([("type", type_of(item_of(array)).map(Value::from))])
}

/// The path of a table : what may be asked of it.
fn table_path(cache: &SchemaCache, schema: &str, table: &ReadTable) -> Value {
    let name = &table.name;
    let filters = || table.columns.iter().map(|column| reference(&format!("rowFilter.{name}.{}", column.name)));
    let (summary, description) = summary_of(table.comment.as_deref());
    let operation = |parameters: Vec<Value>, responses: Value| {
        object([
            ("tags", Some(json!([name]))),
            ("summary", summary.map(Value::from)),
            ("description", description.filter(|text| !text.is_empty()).map(Value::from)),
            ("parameters", Some(Value::Array(parameters))),
            ("responses", Some(responses)),
        ])
    };
    let read = ["select", "order", "range", "rangeUnit", "offset", "limit", "preferCount"].map(reference);
    let rows = json!({ "type": "array", "items": { "$ref": format!("#/definitions/{name}") } });
    let mut path = Map::new();
    path.insert(
        "get".to_owned(),
        operation(
            filters().chain(read).collect(),
            json!({ "200": { "description": "OK", "schema": rows }, "206": { "description": "Partial Content" } }),
        ),
    );
    let writes = cache.table(schema, name).is_some_and(|table| table.insertable || table.updatable || table.deletable);
    if writes {
        let body = format!("body.{name}");
        let done = json!({ "204": { "description": "No Content" } });
        path.insert(
            "post".to_owned(),
            operation(
                [&body, "select", "preferPost"].map(reference).to_vec(),
                json!({ "201": { "description": "Created" } }),
            ),
        );
        path.insert(
            "patch".to_owned(),
            operation(filters().chain([&body, "preferReturn"].map(reference)).collect(), done.clone()),
        );
        path.insert("delete".to_owned(), operation(filters().chain([reference("preferReturn")]).collect(), done));
    }
    Value::Object(path)
}

/// The path of a function : a call by its body, and by its address when it changes nothing.
fn function_path(function: &ReadFunction) -> Value {
    let (summary, description) = summary_of(function.comment.as_deref());
    let operation = |parameters: Option<Value>| {
        object([
            ("tags", Some(json!([format!("(rpc) {}", function.name)]))),
            ("summary", summary.map(Value::from)),
            ("description", description.filter(|text| !text.is_empty()).map(Value::from)),
            ("produces", Some(json!(media_types(false)))),
            ("parameters", parameters),
            ("responses", Some(json!({ "200": { "description": "OK" } }))),
        ])
    };
    let mut path = Map::new();
    if function.volatility != "v" {
        let given: Vec<Value> = function
            .arguments
            .iter()
            .map(|(name, kind, required, variadic)| {
                let of = |kind: &str| type_of(kind).unwrap_or("string");
                if *variadic {
                    let item = item_of(kind);
                    json!({
                        "name": name, "required": required, "in": "query", "type": of(kind), "collectionFormat": "multi",
                        "items": object([("type", type_of(item).map(Value::from)), ("format", Some(Value::from(format_of(item))))]),
                    })
                } else {
                    // An array is one text in an address (`{1,2}`).
                    let kind_said = if of(kind) == "array" { "string" } else { of(kind) };
                    json!({ "name": name, "required": required, "in": "query", "type": kind_said, "format": format_of(kind) })
                }
            })
            .collect();
        path.insert("get".to_owned(), operation(list(given)));
    }
    let properties: Map<String, Value> = function
        .arguments
        .iter()
        .map(|(name, kind, ..)| {
            let said = type_of(kind);
            let property = object([
                ("format", Some(Value::from(format_of(kind)))),
                ("items", (said == Some("array")).then(|| items_of(kind))),
                ("type", said.map(Value::from)),
            ]);
            (name.clone(), property)
        })
        .collect();
    let required: Vec<Value> = function
        .arguments
        .iter()
        .filter(|(.., required, _)| *required)
        .map(|(name, ..)| Value::from(name.as_str()))
        .collect();
    let body = object([
        ("description", function.comment.clone().map(Value::from)),
        ("required", list(required)),
        ("properties", (!properties.is_empty()).then_some(Value::Object(properties))),
        ("type", Some(Value::from("object"))),
    ]);
    path.insert(
        "post".to_owned(),
        operation(Some(json!([
            { "in": "body", "name": "args", "required": true, "schema": body },
            reference("preferParams"),
        ]))),
    );
    Value::Object(path)
}

/// What the API speaks : JSON, one object of it, CSV.
fn media_types(with_csv: bool) -> Vec<&'static str> {
    let mut kinds = vec![
        "application/json",
        "application/vnd.pgrst.object+json;nulls=stripped",
        "application/vnd.pgrst.object+json",
    ];
    if with_csv {
        kinds.push("text/csv");
    }
    kinds
}

/// `parameters` : the ones of every table, then the body and the filters of each.
fn parameters(tables: &[ReadTable]) -> Map<String, Value> {
    let mut all = Map::new();
    let returned = ["return=representation", "return=minimal", "return=none"];
    let resolved = ["resolution=ignore-duplicates", "resolution=merge-duplicates"];
    let prefer = |choices: &[&str]| {
        object([
            ("name", Some(Value::from("Prefer"))),
            ("description", Some(Value::from("Preference"))),
            ("required", Some(Value::from(false))),
            ("enum", (!choices.is_empty()).then(|| json!(choices))),
            ("in", Some(Value::from("header"))),
            ("type", Some(Value::from("string"))),
        ])
    };
    all.insert("preferParams".to_owned(), prefer(&[]));
    all.insert("preferReturn".to_owned(), prefer(&returned));
    all.insert("preferCount".to_owned(), prefer(&["count=none"]));
    all.insert("preferPost".to_owned(), prefer(&[&returned[..], &resolved[..]].concat()));
    let paging = "Limiting and Pagination";
    for (key, name, description, place) in [
        ("select", "select", "Filtering Columns", "query"),
        ("on_conflict", "on_conflict", "On Conflict", "query"),
        ("order", "order", "Ordering", "query"),
        ("range", "Range", paging, "header"),
        ("rangeUnit", "Range-Unit", paging, "header"),
        ("offset", "offset", paging, "query"),
        ("limit", "limit", paging, "query"),
    ] {
        let mut one =
            json!({ "name": name, "description": description, "required": false, "in": place, "type": "string" });
        if key == "rangeUnit" {
            one["default"] = Value::from("items");
        }
        all.insert(key.to_owned(), one);
    }
    for table in tables {
        let name = &table.name;
        all.insert(
            format!("body.{name}"),
            json!({
                "name": name, "description": name, "required": false, "in": "body",
                "schema": { "$ref": format!("#/definitions/{name}") },
            }),
        );
        for column in &table.columns {
            all.insert(
                format!("rowFilter.{name}.{}", column.name),
                object([
                    ("name", Some(Value::from(column.name.as_str()))),
                    ("description", column.comment.clone().map(Value::from)),
                    ("required", Some(Value::from(false))),
                    ("in", Some(Value::from("query"))),
                    ("type", Some(Value::from("string"))),
                ]),
            );
        }
    }
    all
}

/// The document of a schema : from the answers of [`TABLES`] and [`FUNCTIONS`], as the caller. `with_security` : it says that a
/// token goes with a request (`openapi-security-active`).
///
/// # Errors
///
/// When an answer is not the one of its statement.
pub fn document(
    cache: &SchemaCache,
    schema: &str,
    tables: &str,
    functions: &str,
    place: &Place,
    with_security: bool,
) -> Result<Value, String> {
    let unread = |error: serde_json::Error| format!("the OpenAPI document can not be made : {error}");
    let read: Read = serde_json::from_str(tables).map_err(unread)?;
    let mut functions: Vec<ReadFunction> = serde_json::from_str(functions).map_err(unread)?;
    // The ways to call a function of one name share a path : PostgREST shows the last one, of the most arguments.
    functions.sort_by(|a, b| {
        (&a.name, a.arguments.len(), &a.comment, &a.arguments).cmp(&(
            &b.name,
            b.arguments.len(),
            &b.comment,
            &b.arguments,
        ))
    });
    let mut paths = Map::new();
    paths.insert(
        "/".to_owned(),
        json!({ "get": {
            "tags": ["Introspection"], "summary": "OpenAPI description (this document)",
            "produces": ["application/openapi+json", "application/json"], "responses": { "200": { "description": "OK" } },
        } }),
    );
    for table in &read.tables {
        paths.insert(format!("/{}", table.name), table_path(cache, schema, table));
    }
    for function in &functions {
        paths.insert(format!("/rpc/{}", function.name), function_path(function));
    }
    let definitions: Map<String, Value> =
        read.tables.iter().map(|table| (table.name.clone(), definition(cache, schema, table))).collect();
    let (title, description) = summary_of(read.comment.as_deref());
    Ok(object([
        ("swagger", Some(Value::from("2.0"))),
        (
            "info",
            Some(json!({
                "description": description.unwrap_or("This is a dynamic API generated by PostgREST"),
                "title": title.unwrap_or("PostgREST API"),
                "version": VERSION.0,
            })),
        ),
        ("host", Some(Value::from(place.host.as_str()))),
        ("basePath", Some(Value::from(place.path.as_str()))),
        ("schemes", Some(json!([place.scheme]))),
        ("consumes", Some(json!(media_types(true)))),
        ("produces", Some(json!(media_types(true)))),
        ("paths", Some(Value::Object(paths))),
        ("definitions", (!definitions.is_empty()).then_some(Value::Object(definitions))),
        ("parameters", Some(Value::Object(parameters(&read.tables)))),
        (
            "securityDefinitions",
            with_security.then(|| {
                json!({ "JWT": {
                    "description": "Add the token prepending \"Bearer \" (without quotes) to it",
                    "in": "header", "name": "Authorization", "type": "apiKey",
                } })
            }),
        ),
        ("security", with_security.then(|| json!([{ "JWT": [] }]))),
        (
            "externalDocs",
            Some(json!({
                "description": "PostgREST Documentation",
                "url": format!("https://postgrest.org/en/{}/references/api.html", VERSION.1),
            })),
        ),
    ]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_default_is_a_value_when_it_says_one() {
        for (kind, default, wanted) in [
            ("text", "'draft'::text", Some(json!("draft"))),
            ("text", "now()", Some(json!("now()"))),
            ("character varying", "'a b'::character varying", Some(json!("a b"))),
            ("public.status", "'open'::public.status", Some(json!("open"))),
            ("text", "''::text", Some(json!(""))),
            // A quote or a line in it is no JSON text : PostgREST leaves it out.
            ("text", "'a\"b'::text", None),
            ("integer", "0", Some(json!(0))),
            ("integer", "nextval('a_id_seq'::regclass)", None),
            ("numeric", "1.50", Some(json!(1.50))),
            ("boolean", "false", Some(json!(false))),
            ("jsonb", "'{}'::jsonb", None),
            ("text[]", "'{}'::text[]", None),
        ] {
            assert_eq!(default_of(kind, default), wanted, "{kind} {default}");
        }
    }

    #[test]
    fn the_place_of_the_api_is_read_from_its_address() {
        let place = |url: &str| Place::of_url(url).map(|place| (place.scheme, place.host, place.path));
        let of = |scheme: &str, host: &str, path: &str| Some((scheme.to_owned(), host.to_owned(), path.to_owned()));
        assert_eq!(place("http://127.0.0.1:54321"), of("http", "127.0.0.1:54321", "/"));
        assert_eq!(place("https://api.example.com"), of("https", "api.example.com:443", "/"));
        assert_eq!(place("https://api.example.com/rest/v1/"), of("https", "api.example.com:443", "/rest/v1"));
        assert_eq!(place("HTTP://a:b@one"), of("http", "one:80", "/"));
        assert_eq!(place("http://[::1]:8000/"), of("http", "[::1]:8000", "/"));
        assert_eq!(place("api.example.com"), None);
        assert_eq!(place("ftp://api.example.com"), None);
        assert_eq!(place("http://"), None);
    }
}
