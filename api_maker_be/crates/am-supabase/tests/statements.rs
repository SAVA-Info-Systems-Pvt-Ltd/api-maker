//! The statements of the requests the conformance suite sends, built from the sample's catalog. Each one is checked
//! for its shape here ; `AM_SUPABASE_PRINT=<file>` writes them, values inlined, for a run against the sample's database.

use am_supabase::rest::body::{Kind, Payload};
use am_supabase::rest::build::{self, Shape, Write, WriteAsked};
use am_supabase::rest::parse;
use am_supabase::rest::schema::SchemaCache;
use am_supabase::rest::{Count, Media};

const CATALOG: &str = include_str!("data/teamboard_catalog.json");

#[allow(clippy::expect_used, reason = "a test : the catalog is its own data")]
fn cache() -> SchemaCache {
    let schemas = ["public".to_owned(), "graphql_public".to_owned(), "reporting".to_owned()];
    SchemaCache::from_catalog(CATALOG, &schemas).expect("the catalog")
}

/// The reads of `tests/rest.test.ts` : (name, schema, table, query string, media, count).
const READS: &[(&str, &str, &str, &str, Media, bool)] = &[
    ("labels all columns", "public", "labels", "select=*&order=id.asc", Media::Json, false),
    (
        "aliases casts json paths",
        "public",
        "tasks",
        "select=id,name:title,priority_text:priority::text,points:metadata->points,label:metadata->>label&order=id.asc",
        Media::Json,
        false,
    ),
    (
        "task with its project",
        "public",
        "tasks",
        "select=id,title,project:projects(name)&order=id.asc",
        Media::Json,
        false,
    ),
    ("projects with task counts", "public", "projects", "select=name,tasks(count)&order=id.asc", Media::Json, false),
    (
        "tasks with labels",
        "public",
        "tasks",
        "select=title,labels(name)&order=id.asc&labels.order=name.asc",
        Media::Json,
        false,
    ),
    (
        "assignee and creator",
        "public",
        "tasks",
        "select=title,assignee:profiles!tasks_assignee_id_fkey(username),creator:profiles!tasks_created_by_fkey(username)&order=id.asc",
        Media::Json,
        false,
    ),
    (
        "inner join filter",
        "public",
        "tasks",
        "select=title,projects!inner(name)&projects.name=eq.Telescope&order=id.asc",
        Media::Json,
        false,
    ),
    (
        "embedded filter",
        "public",
        "projects",
        "select=name,tasks(title)&tasks.status=eq.done&order=id.asc",
        Media::Json,
        false,
    ),
    ("spread", "public", "tasks", "select=title,...projects(project_name:name)&order=id.asc", Media::Json, false),
    (
        "embedded order and limit",
        "public",
        "projects",
        "select=name,tasks(title)&order=id.asc&tasks.order=title.desc&tasks.limit=1",
        Media::Json,
        false,
    ),
    (
        "gte lt neq",
        "public",
        "tasks",
        "select=id,title&priority=gte.2&priority=lt.5&status=neq.done&order=id.asc",
        Media::Json,
        false,
    ),
    (
        "like any of",
        "public",
        "tasks",
        "select=id,title&title=like(any).%7B%25pad%25,%25mirror%25%7D&order=id.asc",
        Media::Json,
        false,
    ),
    ("in", "public", "tasks", "select=id,title&status=in.(todo,doing)&order=id.asc", Media::Json, false),
    ("array contains", "public", "tasks", "select=id,title&tags=cs.%7Burgent%7D&order=id.asc", Media::Json, false),
    ("range overlaps", "public", "tasks", "select=id,title&estimate=ov.%5B4,6)&order=id.asc", Media::Json, false),
    ("range adjacent", "public", "tasks", "select=id,title&estimate=adj.%5B1,3)&order=id.asc", Media::Json, false),
    (
        "jsonb contains",
        "public",
        "tasks",
        "select=id,title&metadata=cs.%7B%22points%22:5%7D&order=id.asc",
        Media::Json,
        false,
    ),
    ("json path filter", "public", "tasks", "select=id,title&metadata->>label=eq.hot&order=id.asc", Media::Json, false),
    (
        "text search websearch",
        "public",
        "tasks",
        "select=id,title&search=wfts(english).launch%20pad",
        Media::Json,
        false,
    ),
    (
        "or with and",
        "public",
        "tasks",
        "select=id,title&or=(and(status.eq.todo,priority.gte.3),title.ilike.*mirror*)&order=id.asc",
        Media::Json,
        false,
    ),
    ("not contains", "public", "tasks", "select=id,title&tags=not.cs.%7Burgent%7D&order=id.asc", Media::Json, false),
    ("nulls first", "public", "tasks", "select=title,due_on&order=due_on.asc.nullsfirst,id.asc", Media::Json, false),
    ("range and count", "public", "tasks", "select=id,title&order=id.asc&offset=1&limit=2", Media::Json, true),
    ("single", "public", "tasks", "select=title,status&title=eq.Polish%20the%20mirror", Media::Object, false),
    ("csv", "public", "tasks", "select=id,title,status&order=id.asc&limit=3", Media::Csv, false),
    ("reporting schema", "reporting", "team_stats", "select=*&order=task_count.asc", Media::Json, false),
    ("team members", "public", "team_members", "select=role,teams(name),profiles(username)", Media::Json, false),
];

#[test]
fn every_read_of_the_suite_is_built() {
    let cache = cache();
    let mut printed = String::new();
    for (name, schema, table, query, media, count) in READS {
        let table = cache.table_or_error(schema, table).expect("a table");
        let query = parse::query(query).unwrap_or_else(|error| panic!("{name} : {error:?}"));
        let statement = build::read(
            &cache,
            schema,
            table,
            &query,
            Shape { media: *media, count: count.then_some(Count::Exact), max_rows: Some(1000), aggregates: false },
        )
        .unwrap_or_else(|error| panic!("{name} : {error:?}"));
        assert!(statement.sql.starts_with("WITH pgrst_source AS ( SELECT "), "{name} : {}", statement.sql);
        assert_eq!(statement.sql.matches('$').count(), statement.values.len().max(statement.sql.matches('$').count()));
        printed.push_str(&format!("-- {name}\n{};\n", statement.inlined()));
    }
    if let Ok(file) = std::env::var("AM_SUPABASE_PRINT") {
        std::fs::write(file, printed).expect("written");
    }
}

#[test]
fn writes_and_calls_are_built() {
    let cache = cache();
    let labels = cache.table("public", "labels").expect("labels");
    let prefer = parse::prefer(["return=representation"]);
    let of = |body: serde_json::Value| Payload::of_json(body.to_string(), None, false).expect("read");
    let body = of(serde_json::json!({ "name": "design", "color": "#ff00ff" }));
    let query = parse::query("select=*").expect("read");
    let statement = build::write(
        &cache,
        "public",
        labels,
        &query,
        &WriteAsked {
            kind: Write::Insert,
            payload: Some(&body),
            prefer: &prefer,
            media: Media::Object,
            aggregates: false,
        },
    )
    .expect("built");
    assert!(statement.sql.contains("INSERT INTO \"public\".\"labels\"(\"color\", \"name\")"), "{}", statement.sql);
    assert!(statement.sql.contains("RETURNING \"public\".\"labels\".*"), "{}", statement.sql);
    // Without rows to read back, the insert returns nothing of them : the SELECT policies do not apply.
    let minimal = parse::prefer(std::iter::empty::<&str>());
    let statement = build::write(
        &cache,
        "public",
        labels,
        &parse::query("").expect("read"),
        &WriteAsked {
            kind: Write::Insert,
            payload: Some(&body),
            prefer: &minimal,
            media: Media::Json,
            aggregates: false,
        },
    )
    .expect("built");
    assert!(statement.sql.contains("RETURNING 1 )"), "{}", statement.sql);
    // A column the table does not have.
    let unknown = of(serde_json::json!({ "name": "x", "color": "#000000", "nope": 1 }));
    let refused = build::write(
        &cache,
        "public",
        labels,
        &parse::query("").expect("read"),
        &WriteAsked {
            kind: Write::Insert,
            payload: Some(&unknown),
            prefer: &minimal,
            media: Media::Json,
            aggregates: false,
        },
    )
    .expect_err("refused");
    assert_eq!(refused.body()["message"], "Could not find the 'nope' column of 'labels' in the schema cache");

    let add = build::function(&cache, "public", "add_numbers", &["a".to_owned()], &Kind::Json).expect("found");
    assert_eq!(add.name, "add_numbers");
    let missing = build::function(&cache, "public", "add_numbers", &["x".to_owned()], &Kind::Json).expect_err("none");
    assert_eq!(missing.body()["message"], "Could not find the function public.add_numbers(x) in the schema cache");
    assert_eq!(
        missing.body()["details"],
        "Searched for the function public.add_numbers with parameter x or with a single unnamed json/jsonb parameter, but \
         no matches were found in the schema cache."
    );
    let statement = build::call(
        &cache,
        "public",
        add,
        Some("{\"a\":2}"),
        &["a".to_owned()],
        &parse::query("").expect("read"),
        Shape { media: Media::Json, count: None, max_rows: Some(1000), aggregates: false },
    )
    .expect("built");
    assert!(statement.sql.contains("\"public\".\"add_numbers\"(\"a\" := pgrst_args.\"a\")"), "{}", statement.sql);
}

/// Calls of functions which are not there, as Supabase's PostgREST (16.7) answered them on 15 Dec 2026.
#[test]
fn a_function_which_is_not_there_is_said_as_postgrest_says_it() {
    let cache = cache();
    // POST /rpc/no_such_fn with `{}`.
    let missing = build::function(&cache, "public", "no_such_fn", &[], &Kind::Json).expect_err("none");
    assert_eq!(
        missing.body()["message"],
        "Could not find the function public.no_such_fn without parameters in the schema cache"
    );
    assert_eq!(
        missing.body()["details"],
        "Searched for the function public.no_such_fn without parameters or with a single unnamed json/jsonb parameter, \
         but no matches were found in the schema cache."
    );
    // GET /graphql/v1?query=… : the gateway calls GET /rpc/graphql, which looks in public.
    let missing = build::function_by_get(&cache, "public", "graphql", &["query".to_owned()]).expect_err("none");
    assert_eq!((missing.status, missing.code.as_str()), (404, "PGRST202"));
    assert_eq!(missing.body()["message"], "Could not find the function public.graphql(query) in the schema cache");
    assert_eq!(
        missing.body()["details"],
        "Searched for the function public.graphql with parameter query, but no matches were found in the schema cache."
    );
    // GET /rpc/add_numbers?a=1&b=2&extra=3.
    let given = ["a".to_owned(), "b".to_owned(), "extra".to_owned()];
    let missing = build::function_by_get(&cache, "public", "add_numbers", &given).expect_err("none");
    assert_eq!(
        missing.body()["message"],
        "Could not find the function public.add_numbers(a, b, extra) in the schema cache"
    );
    assert_eq!(
        missing.body()["details"],
        "Searched for the function public.add_numbers with parameters a, b, extra, but no matches were found in the \
         schema cache."
    );
    // GET /rpc/no_such_fn.
    let missing = build::function_by_get(&cache, "public", "no_such_fn", &[]).expect_err("none");
    assert_eq!(
        missing.body()["message"],
        "Could not find the function public.no_such_fn without parameters in the schema cache"
    );
    assert_eq!(
        missing.body()["details"],
        "Searched for the function public.no_such_fn without parameters, but no matches were found in the schema cache."
    );
    let given = ["a".to_owned(), "b".to_owned()];
    assert_eq!(build::function_by_get(&cache, "public", "add_numbers", &given).expect("found").name, "add_numbers");

    // A function of a single unnamed `json` argument takes a body : a call by GET does not find it.
    let mut catalog: serde_json::Value = serde_json::from_str(CATALOG).expect("the catalog");
    catalog["functions"].as_array_mut().expect("functions").push(serde_json::json!({
        "oid": 99001, "schema": "public", "name": "take_json", "arg_names": [], "arg_modes": [], "arg_types": [114],
        "input_count": 1, "default_count": 0, "variadic": false, "returns": 114, "returns_set": false,
        "volatility": "v", "comment": null
    }));
    let with_json = SchemaCache::from_catalog(&catalog.to_string(), &["public".to_owned()]).expect("read");
    let given = ["a".to_owned()];
    assert_eq!(
        build::function(&with_json, "public", "take_json", &given, &Kind::Json).expect("found").name,
        "take_json"
    );
    let refused = build::function_by_get(&with_json, "public", "take_json", &given).expect_err("none");
    assert_eq!(refused.status, 404);
}
