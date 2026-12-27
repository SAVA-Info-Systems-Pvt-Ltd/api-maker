//! `gen types typescript` against what the Supabase CLI wrote for the sample project : byte for byte.
//!
//! `data/teamboard_catalog.json` is the answer of the catalog statement on the sample's database (the image of
//! Supabase, PostgreSQL 17, its eleven migrations, 16 Dec 2026) ; the golden file is the one the conformance suite recorded
//! with `supabase gen types`.

use am_supabase::rest::schema::SchemaCache;
use am_supabase::rest::types_ts::{Signatures, database_types};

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
fn the_types_are_the_ones_supabase_wrote() {
    let signatures = Signatures::default();
    same_text(&database_types(&cache(), &["public".to_owned(), "reporting".to_owned()], &signatures), GOLDEN);
}

/// Views of every shape (joins of every kind, nested, grouped, through subqueries, `WITH`, `LATERAL`, `USING` and other
/// views, over a schema which is not exposed), names which JavaScript orders otherwise than bytes, functions whose
/// arguments are not in the order of their names : `data/shapes.sql`, on PostgreSQL 17, with Supabase CLI 2.122.0
/// (22 Dec 2026).
#[test]
#[allow(clippy::expect_used, reason = "a test : the catalog is its own data")]
fn views_of_every_shape_say_what_may_be_null_as_supabase() {
    let schemas = ["shapes".to_owned()];
    let cache = SchemaCache::from_catalog(include_str!("data/shapes_catalog.json"), &schemas).expect("the catalog");
    same_text(&database_types(&cache, &schemas, &Signatures::default()), include_str!("data/shapes_types.ts"));
}

/// Functions of every kind (with and without names, several ways to call one, which PostgREST can not tell apart, computed
/// fields, rows, domains, composite types, sets of one row), views written by a trigger or a rule, arrays of domains, a
/// schema which is not there : `data/callables.sql`, on PostgreSQL 17, with Supabase CLI 3.6.0 (27 Dec 2026).
#[test]
#[allow(clippy::expect_used, reason = "a test : the catalog is its own data")]
fn functions_and_views_of_every_kind_are_written_as_supabase_writes_them() {
    let schemas = ["callables", "callables_other", "nowhere"].map(str::to_owned);
    let cache = SchemaCache::from_catalog(include_str!("data/callables_catalog.json"), &schemas).expect("the catalog");
    let signatures = Signatures::from_json(include_str!("data/callables_signatures.json")).expect("the functions");
    same_text(&database_types(&cache, &schemas, &signatures), include_str!("data/callables_types.ts"));
    assert_eq!(cache.missing, ["nowhere"]);
    assert!(Signatures::from_json("[]").is_err());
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
