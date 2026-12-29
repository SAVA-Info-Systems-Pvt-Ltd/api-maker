//! `gen types typescript` against what the Supabase CLI wrote for the sample project : byte for byte.
//!
//! `data/teamboard_catalog.json` and `data/teamboard_more.json` are the answers of the engine's statements on the sample's database
//! (the image of Supabase, PostgreSQL 17) ; the golden file is what `supabase gen types` writes for it. `catalogs.mjs` of
//! `tools/supabase_compat` makes all of them.

use am_supabase::rest::schema::SchemaCache;
use am_supabase::rest::types_ts::{More, database_types};

const CATALOG: &str = include_str!("data/teamboard_catalog.json");
const GOLDEN: &str = include_str!("../../../tools/supabase_to_api_maker_project/tests/golden/types/database.types.ts");

#[allow(clippy::expect_used, reason = "a test : the catalog is its own data")]
fn cache() -> SchemaCache {
    let schemas = ["public".to_owned(), "graphql_public".to_owned(), "reporting".to_owned()];
    SchemaCache::from_catalog(CATALOG, &schemas).expect("the catalog")
}

/// Panics with the first line which differs, and a little around it.
fn same_text(written: &str, golden: &str) {
    if written != golden {
        let wanted: Vec<&str> = golden.split('\n').collect();
        let made: Vec<&str> = written.split('\n').collect();
        let at = wanted.iter().zip(made.iter()).position(|(a, b)| a != b).unwrap_or(wanted.len().min(made.len()));
        let from = at.saturating_sub(3);
        panic!(
            "line {} differs\n--- wanted\n{}\n--- made\n{}",
            at + 1,
            wanted[from..(at + 4).min(wanted.len())].join("\n"),
            made[from..(at + 4).min(made.len())].join("\n")
        );
    }
}

#[test]
#[allow(clippy::expect_used, reason = "a test : the catalog is its own data")]
fn the_types_are_the_ones_supabase_wrote() {
    let more = More::from_json(include_str!("data/teamboard_more.json")).expect("what else the database says");
    same_text(&database_types(&cache(), &["public".to_owned(), "reporting".to_owned()], &more), GOLDEN);
}

/// Panics where the types of a database are not the ones Supabase wrote for it. The three files of each come from one run of
/// `tools/supabase_compat/catalogs.mjs`, on PostgreSQL 17, with Supabase CLI 3.8.0 (29 Dec 2026).
#[allow(clippy::expect_used, reason = "a test : the catalog is its own data")]
fn as_supabase_writes_them(schemas: &[&str], catalog: &str, more: &str, types: &str) -> SchemaCache {
    let schemas: Vec<String> = schemas.iter().map(|schema| (*schema).to_owned()).collect();
    let cache = SchemaCache::from_catalog(catalog, &schemas).expect("the catalog");
    let more = More::from_json(more).expect("what else the database says");
    same_text(&database_types(&cache, &schemas, &more), types);
    cache
}

/// Views of every shape (joins of every kind, nested, grouped, through subqueries, `WITH`, `LATERAL`, `USING` and other
/// views, over a schema which is not exposed), names which JavaScript orders otherwise than bytes, functions whose
/// arguments are not in the order of their names : `data/shapes.sql`.
#[test]
fn views_of_every_shape_say_what_may_be_null_as_supabase() {
    as_supabase_writes_them(
        &["shapes"],
        include_str!("data/shapes_catalog.json"),
        include_str!("data/shapes_more.json"),
        include_str!("data/shapes_types.ts"),
    );
}

/// Functions of every kind (with and without names, several ways to call one, which PostgREST can not tell apart, computed
/// fields, rows, domains, composite types, sets of one row), views written by a trigger or a rule, arrays of domains, a
/// schema which is not there : `data/callables.sql`.
#[test]
fn functions_and_views_of_every_kind_are_written_as_supabase_writes_them() {
    let cache = as_supabase_writes_them(
        &["callables", "callables_other", "nowhere"],
        include_str!("data/callables_catalog.json"),
        include_str!("data/callables_more.json"),
        include_str!("data/callables_types.ts"),
    );
    assert_eq!(cache.missing, ["nowhere"]);
    assert!(More::from_json("[]").is_err());
}

/// What is never null in a view (constants, counts, `coalesce`, casts, and what an outer join, `UNION` or grouping sets take away),
/// what a comment says of a column, domains of domains and lists of them in columns, arguments and attributes : the database of the
/// story `types` (`tools/supabase_compat/stories/types.mjs`).
#[test]
fn what_is_never_null_is_found_as_supabase_finds_it() {
    as_supabase_writes_them(
        &["typed", "typed_else"],
        include_str!("data/typed_catalog.json"),
        include_str!("data/typed_more.json"),
        include_str!("data/typed_types.ts"),
    );
}

#[test]
fn the_views_take_the_nullability_and_the_relationships_of_their_columns() {
    let cache = cache();
    let overview = cache.table("public", "task_overview").expect("the view");
    let origin_of =
        |name: &str| overview.column(name).and_then(|column| column.origin.clone()).map(|(_, column)| column);
    assert_eq!(origin_of("project_name").as_deref(), Some("name"));
    assert_eq!(origin_of("team_id").as_deref(), Some("team_id"));
    let stats = cache.table("reporting", "team_stats").expect("the view");
    assert!(stats.column("task_count").is_some_and(|column| column.origin.is_none()));
    // The view shows `tasks.id` : what references `tasks(id)` references the view too.
    let comments: Vec<_> = cache
        .relationships_from("public", "comments")
        .map(|found| (found.constraint.clone(), found.foreign_table.1.clone()))
        .collect();
    assert!(comments.contains(&("comments_task_id_fkey".to_owned(), "task_overview".to_owned())));
    assert!(comments.contains(&("comments_task_id_fkey".to_owned(), "tasks".to_owned())));
}

#[test]
fn relationships_are_found_as_postgrest_finds_them() {
    let cache = cache();
    let project = cache.relationship("public", "tasks", "projects", None).expect("one");
    assert_eq!(project.cardinality_name(), "many-to-one");
    let tasks = cache.relationship("public", "projects", "tasks", None).expect("one");
    assert_eq!(tasks.cardinality_name(), "one-to-many");
    let labels = cache.relationship("public", "tasks", "labels", None).expect("one");
    assert_eq!(labels.cardinality_name(), "many-to-many");
    let assignee = cache.relationship("public", "tasks", "profiles", Some("tasks_assignee_id_fkey")).expect("one");
    assert_eq!(assignee.columns, [("assignee_id".to_owned(), "id".to_owned())]);
    let ambiguous = cache.relationship("public", "tasks", "profiles", None).expect_err("two");
    assert_eq!(ambiguous.status, 300);
    assert_eq!(
        ambiguous.body(),
        serde_json::json!({
            "code": "PGRST201",
            "details": [
                { "cardinality": "many-to-one", "embedding": "tasks with profiles", "relationship": "tasks_assignee_id_fkey using tasks(assignee_id) and profiles(id)" },
                { "cardinality": "many-to-one", "embedding": "tasks with profiles", "relationship": "tasks_created_by_fkey using tasks(created_by) and profiles(id)" },
            ],
            "hint": "Try changing 'profiles' to one of the following: 'profiles!tasks_assignee_id_fkey', 'profiles!tasks_created_by_fkey'. Find the desired relationship in the 'details' key.",
            "message": "Could not embed because more than one relationship was found for 'tasks' and 'profiles'",
        })
    );
    let none = cache.relationship("public", "labels", "teams", None).expect_err("none");
    assert_eq!(none.code, "PGRST200");
}
