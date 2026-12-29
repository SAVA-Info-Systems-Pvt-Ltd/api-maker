//! The statements of the reads PostgREST plans in a way of its own (aggregates, spreads, orders by an embedded table,
//! embedded tables which are only filters) and of the writes which are refused, built from the catalog of a small shop
//! (`tests/data/shop_catalog.json` : the one of `postgrest/shop.sql` in am-core, whose answers are compared with
//! PostgREST's there).

#![allow(clippy::expect_used, reason = "a test : the catalog is its own data")]

use am_supabase::rest::body::Payload;
use am_supabase::rest::build::{self, Session, Shape, Statement, Write, WriteAsked};
use am_supabase::rest::error::ApiError;
use am_supabase::rest::parse::{self, Reading};
use am_supabase::rest::schema::SchemaCache;
use am_supabase::rest::{Count, Media};

const CATALOG: &str = include_str!("data/shop_catalog.json");

fn cache() -> SchemaCache {
    SchemaCache::from_catalog(CATALOG, &["shop".to_owned()]).expect("the catalog")
}

const SHAPE: Shape = Shape { media: Media::Json, count: None, max_rows: None, aggregates: true };

fn read_with(table: &str, query: &str, shape: Shape) -> Result<Statement, ApiError> {
    let cache = cache();
    let query = parse::query(query)?;
    build::read(&cache, "shop", cache.table_or_error("shop", table)?, &query, shape)
}

/// The rows of a read : what stands inside `pgrst_source AS ( … )`.
fn rows_of(table: &str, query: &str) -> String {
    let statement = read_with(table, query, SHAPE).unwrap_or_else(|error| panic!("{query} : {error:?}"));
    let inside = statement.sql.strip_prefix("WITH pgrst_source AS ( ").expect("the source");
    inside.split(" ) SELECT null::bigint AS total_result_set").next().expect("its end").to_owned()
}

fn refused(table: &str, query: &str) -> ApiError {
    read_with(table, query, SHAPE).err().unwrap_or_else(|| panic!("{query} is refused"))
}

#[test]
fn an_aggregate_groups_by_what_stands_beside_it() {
    assert_eq!(
        rows_of("tasks", "select=estimate.sum()"),
        "SELECT SUM(\"shop\".\"tasks\".\"estimate\") FROM \"shop\".\"tasks\""
    );
    assert_eq!(
        rows_of("tasks", "select=project_id,total:estimate::int.sum()::text,count()&done=is.false&order=project_id"),
        "SELECT \"shop\".\"tasks\".\"project_id\", CAST( SUM(CAST( \"shop\".\"tasks\".\"estimate\" AS int )) AS text ) AS \"total\", \
         COUNT(\"shop\".\"tasks\".*) FROM \"shop\".\"tasks\" WHERE \"shop\".\"tasks\".\"done\" IS FALSE \
         GROUP BY \"shop\".\"tasks\".\"project_id\" ORDER BY \"shop\".\"tasks\".\"project_id\""
    );
    // By the name of a column which has one, and by each column of `*`.
    assert!(rows_of("projects", "select=tier:meta->>tier,budget.avg()").ends_with(" GROUP BY \"tier\""));
    assert!(rows_of("clients", "select=*,count()").ends_with(
        " GROUP BY \"shop\".\"clients\".\"id\", \"shop\".\"clients\".\"name\", \"shop\".\"clients\".\"country\""
    ));
    // An embedded table is grouped by too, as the value it is.
    assert!(rows_of("tasks", "select=projects(name),points.max()").ends_with(" ON TRUE GROUP BY \"projects\""));
    // Without one, nothing is grouped : `count` alone is PostgreSQL's own `count("tasks")`.
    let legacy = rows_of("projects", "select=name,tasks(count)");
    assert!(legacy.contains("SELECT \"tasks_1\".\"count\" FROM \"shop\".\"tasks\" AS \"tasks_1\""), "{legacy}");
    assert!(!legacy.contains("GROUP BY"));
}

#[test]
fn an_aggregate_of_a_spread_is_made_by_the_level_above() {
    let rows = rows_of("tasks", "select=done,...projects(total:budget.sum())&order=done");
    assert!(
        rows.starts_with("SELECT \"shop\".\"tasks\".\"done\", SUM(\"tasks_projects_1\".\"total\") AS \"total\" FROM"),
        "{rows}"
    );
    assert!(
        rows.contains("SELECT \"projects_1\".\"budget\" AS \"total\" FROM \"shop\".\"projects\" AS \"projects_1\""),
        "{rows}"
    );
    assert!(rows.ends_with("GROUP BY \"shop\".\"tasks\".\"done\" ORDER BY \"shop\".\"tasks\".\"done\""), "{rows}");
    // Through two spreads : the first level which is none makes it.
    let rows = rows_of("tasks", "select=...projects(...clients(country,name.count())),estimate.sum()");
    assert!(rows.contains("COUNT(\"tasks_projects_1\".\"count\") AS \"count\""), "{rows}");
    assert!(
        rows.contains("SELECT \"projects_clients_2\".\"country\", \"projects_clients_2\".\"count\" FROM"),
        "{rows}"
    );
    assert!(rows.ends_with("GROUP BY \"tasks_projects_1\".\"country\""), "{rows}");
    // PostgREST does not make one of a to-many spread.
    let error = refused("projects", "select=name,...tasks(estimate.sum())");
    assert_eq!((error.status, error.code.as_str()), (400, "PGRST127"));
    assert_eq!(*error.details, "Aggregates are not implemented for one-to-many or many-to-many spreads.");
}

#[test]
fn aggregates_are_refused_where_they_are_not_allowed() {
    let closed = Shape { aggregates: false, ..SHAPE };
    for query in [
        "select=estimate.sum()",
        "select=count()",
        "select=title,projects(budget.max())",
        "select=...projects(count())",
    ] {
        let error = read_with("tasks", query, closed).expect_err(query);
        assert_eq!((error.status, error.code.as_str()), (400, "PGRST123"), "{query}");
    }
    // A name which is not known is said first ; the older count stays allowed.
    assert_eq!(read_with("tasks", "select=points.sum(),nope(x)", closed).expect_err("refused").code, "PGRST200");
    assert!(read_with("projects", "select=name,tasks(count)", closed).is_ok());
}

#[test]
fn a_spread_of_many_rows_gives_lists_in_their_order() {
    let rows =
        rows_of("projects", "select=name,...tasks(title,points)&tasks.order=points.desc.nullslast&tasks.limit=2");
    assert!(rows.starts_with(
        "SELECT \"shop\".\"projects\".\"name\", \"projects_tasks_1\".\"title\", \"projects_tasks_1\".\"points\" FROM"
    ));
    let order = "ORDER BY \"projects_tasks_1\".\"projects_tasks_1_order_1\" DESC NULLS LAST";
    for key in ["title", "points"] {
        let list = format!("COALESCE(json_agg(\"projects_tasks_1\".\"{key}\" {order}), '[]')::jsonb AS \"{key}\"");
        assert!(rows.contains(&list), "{rows}");
    }
    // The limit is of the ordered rows.
    assert!(rows.contains("\"tasks_1\".\"points\" AS \"projects_tasks_1_order_1\" FROM"), "{rows}");
    assert!(rows.contains("ORDER BY \"tasks_1\".\"points\" DESC NULLS LAST LIMIT 2 )"), "{rows}");
    // `*` of many rows is each of its columns, of one row the row.
    assert!(
        rows_of("clients", "select=...projects(*)")
            .starts_with("SELECT \"clients_projects_1\".\"id\", \"clients_projects_1\".\"name\", ")
    );
    assert!(rows_of("projects", "select=...clients(*)").starts_with("SELECT \"projects_clients_1\".* FROM"));
}

#[test]
fn rows_are_ordered_by_an_embedded_table_of_one_row() {
    let rows = rows_of("tasks", "select=title,project:projects(name)&order=project(name).desc,id");
    assert!(rows.ends_with(" ON TRUE ORDER BY \"tasks_project_1\".\"name\" DESC, \"shop\".\"tasks\".\"id\""), "{rows}");
    let many = refused("projects", "select=name,tasks(title)&order=tasks(title)");
    assert_eq!((many.status, many.code.as_str()), (400, "PGRST118"));
    assert_eq!(*many.details, "'projects' and 'tasks' do not form a many-to-one or one-to-one relationship");
}

#[test]
fn an_embedded_table_may_be_a_filter_only() {
    // Without one of its rows, with one, and the same as a count.
    let none = rows_of("tasks", "select=title,projects(name)&projects=is.null");
    assert!(none.ends_with(" WHERE \"tasks_projects_1\" IS NOT DISTINCT FROM NULL"), "{none}");
    let some = rows_of("tasks", "select=title,projects(name)&projects=not.is.null");
    assert!(some.ends_with(" WHERE \"tasks_projects_1\" IS DISTINCT FROM NULL"), "{some}");
    let counted = read_with(
        "projects",
        "select=name,tasks(title)&tasks=is.null&tasks.done=is.true",
        Shape { count: Some(Count::Exact), max_rows: Some(1000), ..SHAPE },
    )
    .expect("built");
    assert!(
        counted.sql.contains(
            "SELECT 1 FROM \"shop\".\"projects\" WHERE NOT EXISTS ( SELECT 1 FROM \"shop\".\"tasks\" AS \"tasks_1\" \
             WHERE \"tasks_1\".\"done\" IS TRUE AND \"tasks_1\".\"project_id\" = \"shop\".\"projects\".\"id\" )"
        ),
        "{}",
        counted.sql
    );
    // Nothing asked of it : it joins, and is not in the answer.
    let empty = rows_of("tasks", "select=title,projects!inner()&projects.name=eq.Rocket");
    assert!(
        empty.starts_with("SELECT \"shop\".\"tasks\".\"title\" FROM \"shop\".\"tasks\" INNER JOIN LATERAL"),
        "{empty}"
    );
}

#[test]
fn a_planned_or_an_estimated_count_asks_the_planner() {
    let query = "select=meta->>tier,tasks!inner(title)&name=eq.Rocket&tasks.done=is.true&limit=5";
    let shape = |count| Shape { count, max_rows: Some(1000), ..SHAPE };
    let read = |count| read_with("projects", query, shape(count)).expect("built");
    let counted = "SELECT 1 FROM \"shop\".\"projects\" WHERE \"shop\".\"projects\".\"name\" = $PLACE AND EXISTS ( SELECT 1 \
                   FROM \"shop\".\"tasks\" AS \"tasks_1\" WHERE \"tasks_1\".\"done\" IS TRUE \
                   AND \"tasks_1\".\"project_id\" = \"shop\".\"projects\".\"id\" )";
    let total = |sql: &str| {
        let before = sql.split(" AS total_result_set").next().unwrap();
        let from = before.rfind(" ) SELECT ").unwrap();
        let count = before.find(", pgrst_source_count AS ( ").map(|start| before[start..from].to_owned());
        count.unwrap_or_default() + " " + &before[from + " ) SELECT ".len()..]
    };
    // The count is a part of its own : it does not see the keys of the answer.
    let whole = |limit: &str| {
        let counted = counted.replace("$PLACE", "$2");
        format!(", pgrst_source_count AS ( {counted}{limit} (SELECT pg_catalog.count(*) FROM pgrst_source_count)")
    };
    let none = read(None);
    assert_eq!((total(&none.sql).as_str(), none.count_plan), (" null::bigint", None));
    let exact = read(Some(Count::Exact));
    assert_eq!((total(&exact.sql), exact.count_plan), (whole(""), None));
    // An estimate counts one row more than a page may have, and what the planner thinks goes with it.
    let estimated = read(Some(Count::Estimated));
    assert_eq!(total(&estimated.sql), whole(" LIMIT 1001"));
    let planned = read(Some(Count::Planned));
    assert_eq!(total(&planned.sql), " null::bigint");
    for statement in [estimated, planned] {
        let plan = statement.count_plan.expect("the plan");
        assert_eq!(plan.sql, format!("EXPLAIN (FORMAT JSON) {}", counted.replace("$PLACE", "$1")));
        assert_eq!(plan.values, [Some("Rocket".to_owned())]);
    }
    // Without a limit of the rows of a page, every row is counted.
    let unlimited = read_with("projects", query, Shape { count: Some(Count::Estimated), ..SHAPE }).expect("built");
    assert_eq!(total(&unlimited.sql), whole(""));
    // Where nothing is left out, the rows of the answer are all of them.
    let every = "select=name&name=eq.Rocket";
    let all = read_with("projects", every, Shape { count: Some(Count::Exact), ..SHAPE }).expect("built");
    assert_eq!(total(&all.sql), " pg_catalog.count(_postgrest_t)");
}

#[test]
fn the_total_of_a_read_is_the_count_or_what_the_planner_says() {
    let plan = r#"[{"Plan": {"Node Type": "Seq Scan", "Plan Rows": 2036, "Plan Width": 4}}]"#;
    assert_eq!(build::planned_rows(plan), Some(2036));
    assert_eq!(build::planned_rows("[]"), None);
    let total = |count, most, counted, planned| build::total(count, most, counted, planned);
    assert_eq!(total(None, Some(1000), None, None), None);
    assert_eq!(total(Some(Count::Exact), Some(1000), Some(5000), None), Some(5000));
    assert_eq!(total(Some(Count::Planned), Some(1000), None, Some(7)), Some(7));
    // Exact as far as a page may go, then the larger of the two.
    assert_eq!(total(Some(Count::Estimated), Some(1000), Some(1000), Some(1500)), Some(1000));
    assert_eq!(total(Some(Count::Estimated), Some(1000), Some(1001), Some(2036)), Some(2036));
    assert_eq!(total(Some(Count::Estimated), Some(1000), Some(1001), Some(12)), Some(1001));
    assert_eq!(total(Some(Count::Estimated), None, Some(5), Some(9)), Some(9));
}

#[test]
fn a_function_of_a_row_is_an_embedded_table() {
    let one = rows_of("projects", "select=name,boss(name)");
    assert!(one.contains("row_to_json(\"projects_boss_1\".*)::jsonb AS \"boss\""), "{one}");
    assert!(one.contains("FROM \"shop\".\"boss\"(\"projects\"::\"shop\".\"projects\") AS \"clients_1\""), "{one}");
    let many = rows_of("projects", "select=name,recent(title)");
    assert!(many.contains("COALESCE( \"projects_recent_1\".\"projects_recent_1\", '[]') AS \"recent\""), "{many}");
}

#[test]
fn a_name_the_select_does_not_have_is_never_left_out() {
    for query in [
        "select=title&projects.name=eq.Rocket",
        "select=title&projects.order=name",
        "select=title&projects.limit=1",
        "select=title&projects.or=(name.eq.Rocket,id.eq.1)",
        "select=title&order=projects(name)",
    ] {
        let error = refused("tasks", query);
        assert_eq!((error.status, error.code.as_str()), (400, "PGRST108"), "{query}");
        assert_eq!(error.message, "'projects' is not an embedded resource in this request");
        assert_eq!(*error.hint, "Verify that 'projects' is included in the 'select' query parameter.");
    }
    assert_eq!(
        refused("clients", "select=name,projects(name)&projects.tasks.done=is.true").message,
        "'tasks' is not an embedded resource in this request"
    );
}

fn write(kind: Write, table: &str, query: &str, body: Option<&str>, prefer: &str) -> Result<Statement, ApiError> {
    let cache = cache();
    let query = parse::query_for(query, Reading { put: kind == Write::Put, ..Reading::default() })?;
    let payload = body.map(|body| Payload::of_json(body.to_owned(), query.columns.as_deref(), false)).transpose()?;
    let prefer = &parse::prefer([prefer]);
    let asked = WriteAsked { kind, payload: payload.as_ref(), prefer, media: Media::Json, aggregates: true };
    build::write(&cache, "shop", cache.table_or_error("shop", table)?, &query, &asked)
}

#[test]
fn a_write_of_every_row_is_refused() {
    // Supabase's `safeupdate` : what an app forgot to filter is not deleted.
    for (kind, body, said) in [
        (Write::Delete, None, "DELETE requires a WHERE clause"),
        (Write::Update, Some(r#"{"name":"x"}"#), "UPDATE requires a WHERE clause"),
    ] {
        for query in ["", "limit=1&order=id", "select=id,projects(name)&projects.name=eq.Rocket"] {
            let error = write(kind, "clients", query, body, "return=representation").expect_err("refused");
            assert_eq!((error.status, error.code.as_str(), error.message.as_str()), (400, "21000", said), "{query}");
        }
        // A filter of a table which is not embedded is no filter of the write either.
        let error = write(kind, "clients", "projects.name=eq.Rocket", body, "").expect_err("refused");
        assert_eq!(error.code, "PGRST108");
        assert!(write(kind, "clients", "id=eq.1", body, "").is_ok());
    }
    // Nothing to set changes no row.
    let nothing = write(Write::Update, "clients", "", Some("{}"), "").expect("built");
    assert!(nothing.sql.contains("WHERE FALSE"), "{}", nothing.sql);
}

#[test]
fn the_rows_written_are_read_back_without_what_is_the_engine_s() {
    let body = r#"[{"id":1,"name":"al"}]"#;
    let merged = write(Write::Insert, "people", "", Some(body), "resolution=merge-duplicates,return=representation")
        .expect("built");
    // The rows inserted are counted as PostgREST counts them : a view has no `xmax`.
    assert!(merged.sql.contains("set_config('pgrst.inserted'"), "{}", merged.sql);
    assert!(!merged.sql.contains("xmax"), "{}", merged.sql);
    assert!(merged.sql.contains(" RETURNING \"shop\".\"people\".* )"), "{}", merged.sql);
    assert!(
        merged.sql.contains("FROM ( SELECT \"people\".* FROM pgrst_source AS \"people\" ) _postgrest_t"),
        "{}",
        merged.sql
    );
    let summed =
        write(Write::Insert, "people", "select=rate.sum()", Some(body), "return=representation").expect("built");
    assert!(summed.sql.contains("SELECT SUM(\"people\".\"rate\") FROM pgrst_source AS \"people\""), "{}", summed.sql);
}

/// A role may be allowed to read some columns of a table only : a write gives back what the request selects, what its
/// embedded tables are joined by, and the primary key.
#[test]
fn a_write_gives_back_no_more_than_it_is_asked_for() {
    let returning = |table: &str, query: &str, prefer: &str| {
        let body = Some(r#"{"id":9}"#);
        let sql = write(Write::Insert, table, query, body, prefer).expect(query).sql;
        let after = sql.split(" RETURNING ").nth(1).expect("what it gives back");
        after.split(" ) SELECT ").next().expect("its end").replace(&format!("\"shop\".\"{table}\"."), "")
    };
    let whole = "return=representation";
    assert_eq!(returning("tasks", "select=title", whole), "\"id\", \"title\"");
    assert_eq!(returning("tasks", "select=title,projects(name)", whole), "\"id\", \"project_id\", \"title\"");
    assert_eq!(returning("tasks", "select=title,meta->>x", whole), "\"id\", \"meta\", \"title\"");
    for all in ["", "select=*", "select=title,*", "select=count()"] {
        assert_eq!(returning("tasks", all, whole), "*", "{all}");
    }
    assert_eq!(returning("projects", "select=name,boss(name)", whole), "*", "a function of the row takes all of it");
    assert_eq!(returning("tasks", "select=title", "return=headers-only"), "\"id\", \"title\"");
    assert_eq!(returning("tasks", "select=title", "return=minimal"), "1");
    assert_eq!(returning("tasks", "select=title", ""), "1");
}

/// The columns are set in the order of their names, each read as the type of its column, whatever the order of the body.
#[test]
fn the_columns_of_a_body_are_read_by_their_types() {
    let sql = |kind, query: &str, body: &str| write(kind, "tasks", query, Some(body), "").expect(body).sql;
    let one = sql(Write::Insert, "", r#"{"title":"a","id":9}"#);
    assert!(
        one.contains(
            "INSERT INTO \"shop\".\"tasks\"(\"id\", \"title\") SELECT pgrst_body.\"id\", pgrst_body.\"title\" FROM "
        ),
        "{one}"
    );
    assert!(
        one.contains("(SELECT \"id\", \"title\" FROM json_to_record(pgrst_payload.json_data) AS _(\"id\" "),
        "{one}"
    );
    let list = sql(Write::Insert, "", r#" [{"title":"a"}]"#);
    assert!(list.contains("FROM json_to_recordset(pgrst_payload.json_data) AS _(\"title\" text)"), "{list}");
    // Rows which give nothing : one for each object.
    assert!(sql(Write::Insert, "", "{}").contains("INSERT INTO \"shop\".\"tasks\" SELECT  FROM "));
    assert!(sql(Write::Insert, "", "{}").contains("LATERAL (SELECT  FROM (VALUES (1)) _) pgrst_body"));
    assert!(
        sql(Write::Insert, "", "[{},{}]")
            .contains("LATERAL (SELECT  FROM json_array_elements(pgrst_payload.json_data) _)")
    );
    let changed = sql(Write::Update, "id=eq.1&or=(done.is.true,id.eq.1)", r#"[{"title":"a"}]"#);
    assert!(changed.contains("UPDATE \"shop\".\"tasks\" SET \"title\" = pgrst_body.\"title\" FROM "), "{changed}");
    // Its filters, then the trees of conditions : the ones of its embedded tables too, as PostgREST does it.
    assert!(
        changed.contains(" WHERE \"shop\".\"tasks\".\"id\" = $1 AND (\"shop\".\"tasks\".\"done\" IS TRUE OR "),
        "{changed}"
    );
    let error = write(Write::Insert, "tasks", "", Some(r#"{"zz":1,"nope":1,"id":1}"#), "").expect_err("refused");
    assert_eq!(error.message, "Could not find the 'nope' column of 'tasks' in the schema cache", "the first by name");
}

#[test]
fn a_table_without_a_key_has_no_conflicts() {
    let mut catalog: serde_json::Value = serde_json::from_str(CATALOG).expect("the catalog");
    catalog["constraints"].as_array_mut().expect("a list").retain(|one| one["kind"] != "p");
    let cache = SchemaCache::from_catalog(&catalog.to_string(), &["shop".to_owned()]).expect("read");
    let payload = Payload::of_json(r#"{"id":1}"#.to_owned(), None, false).expect("read");
    let prefer = &parse::prefer(["resolution=merge-duplicates"]);
    let asked =
        WriteAsked { kind: Write::Insert, payload: Some(&payload), prefer, media: Media::Json, aggregates: true };
    let built = |query: &str| {
        build::write(&cache, "shop", cache.table("shop", "tasks").expect("tasks"), &parse::query(query)?, &asked)
    };
    assert!(!built("").expect("built").sql.contains("ON CONFLICT"));
    assert!(built("on_conflict=id").expect("built").sql.contains(" ON CONFLICT(\"id\") DO UPDATE SET "));
}

#[test]
fn a_key_which_is_left_out_takes_its_default() {
    let body = r#"[{"id":70,"title":"a"},{"id":71,"title":"b"}]"#;
    let query = "columns=id,title,done,points";
    let built = write(Write::Insert, "tasks", query, Some(body), "missing=default").expect("built");
    assert!(built.sql.contains("jsonb_agg(jsonb_build_object('done', false) || elem) AS val"), "{}", built.sql);
    let nulls = write(Write::Insert, "tasks", query, Some(body), "").expect("built");
    assert!(!nulls.sql.contains("jsonb_build_object"), "{}", nulls.sql);
}

#[test]
fn a_put_names_its_one_row() {
    let put = |query: &str, body: &str| write(Write::Put, "people", query, Some(body), "").map_err(|error| error.code);
    assert!(put("id=eq.1", r#"{"id":1,"name":"al"}"#).is_ok());
    assert!(put("id=eq.1", r#"[{"id":1,"name":"al"}]"#).is_ok());
    // The row of the body has to be that one : the database compares them, as it reads both.
    let sql = write(Write::Put, "people", "id=eq.1", Some(r#"{"id":2,"name":"al"}"#), "").expect("built").sql;
    assert!(sql.contains(" <> '0' AND pgrst_body.\"id\" = $2 ON CONFLICT(\"id\")"), "{sql}");
    for query in ["name=eq.alice", "", "id=gt.1", "id=eq.1&name=eq.al", "id=not.eq.1", "or=(id.eq.1,id.eq.2)"] {
        assert_eq!(put(query, r#"{"id":1,"name":"al"}"#), Err("PGRST105".to_owned()), "{query}");
    }
    assert_eq!(put("id=eq.1&limit=1", r#"{"id":1,"name":"al"}"#), Err("PGRST114".to_owned()));
}

#[test]
fn a_request_runs_under_the_settings_of_its_role() {
    let cache = cache();
    // `anon` has its own time limit, over the one of PostgREST's connection ; the service role has the connection's.
    assert_eq!(cache.settings_of("anon"), [("statement_timeout", "3s"), ("lock_timeout", "8s")]);
    assert_eq!(cache.settings_of("service_role"), [("statement_timeout", "8s"), ("lock_timeout", "8s")]);
    // Never the search path of a role : the request says its own.
    assert!(cache.settings_of("postgres").iter().all(|(name, _)| *name != "search_path"));
    assert_eq!(cache.postgrest_setting("db_aggregates_enabled"), Some("true"));
    assert_eq!(cache.postgrest_setting("db_max_rows"), Some("50"));
    assert_eq!(cache.postgrest_setting("db_pre_request"), Some("shop.gate"));
    assert_eq!(cache.postgrest_setting("db_schemas"), None);
    let limits = cache.settings_of("anon");
    let path = ["shop".to_owned()];
    let statement = build::settings(&Session {
        role: "anon",
        claims: "{}",
        method: "GET",
        path: "/rest/v1/tasks",
        headers: "{}",
        cookies: "{}",
        search_path: &path,
        limits: &limits,
        timezone: None,
        of_function: &[("statement_timeout", "60s")],
    });
    assert!(statement.sql.contains("set_config('statement_timeout', $8, true)"), "{}", statement.sql);
    assert_eq!(statement.values[7].as_deref(), Some("3s"));
    // The ones of the function which is called come last : they count.
    assert!(statement.sql.ends_with("set_config('statement_timeout', $10, true)"), "{}", statement.sql);
    assert_eq!(statement.values[9].as_deref(), Some("60s"));
}
