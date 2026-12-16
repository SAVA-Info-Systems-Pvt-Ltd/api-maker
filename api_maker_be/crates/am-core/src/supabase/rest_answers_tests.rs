//! `/rest/v1` against what PostgREST answered : 246 requests (aggregates, grouping, spreads, orders by embedded tables,
//! computed relationships, writes, errors) asked of PostgREST 16.7 on the schema of `testdata/postgrest/shop.sql`, and
//! asked here of the engine. The test needs a database with Supabase's roles (`AM_TEST_SUPABASE_DB`) : else it does
//! nothing.

use std::collections::BTreeMap;

use serde::Deserialize;
use serde_json::Value;

use super::*;

const SCHEMA: &str = include_str!("testdata/postgrest/shop.sql");
const ANSWERS: &str = include_str!("testdata/postgrest/answers.jsonl");

/// A request, and what PostgREST answered.
#[derive(Debug, Deserialize)]
struct Recorded {
    name: String,
    method: String,
    path: String,
    #[serde(default)]
    headers: BTreeMap<String, String>,
    body: Option<String>,
    status: u16,
    range: Option<String>,
    #[serde(rename = "type")]
    media: Option<String>,
    answer: String,
    /// Without aggregate functions, it is refused (`PGRST123`).
    #[serde(default)]
    needs_aggregates: bool,
}

/// Where the engine answers another way on purpose : it answers what PostgREST can not, or says one thing less.
const ELSEWHERE: &[(&str, &str)] = &[
    ("json group", "grouped and ordered by the same path into JSON : PostgREST's own parameters make them two"),
    ("json group alias", "the same"),
    ("agg and empty embed", "an embedded table which is only a filter is no group"),
    ("rpc filter order", "the rows of a function are filtered and ordered by columns the select leaves out"),
    ("rpc embed", "the same"),
    ("planned", "the planned count is the exact one"),
];
/// The hint PostgREST finds among the names it knows (`Perhaps you meant …`) is not searched for.
const WITHOUT_HINT: &[&str] = &["spread star agg", "self name", "agg precedence rel"];
/// Rows without an order, in any order.
const ANY_ORDER: &[&str] = &["spread agg with column", "spread agg nested", "root agg with to-one embed no order"];

fn recorded() -> Vec<Recorded> {
    ANSWERS.lines().map(|line| serde_json::from_str(line).unwrap_or_else(|error| panic!("{error} : {line}"))).collect()
}

fn asked(request: &Recorded, key: &str) -> Asked {
    let (path, query) = request.path.split_once('?').unwrap_or((&request.path, ""));
    let mut headers: Vec<(String, String)> =
        request.headers.iter().map(|(name, value)| (name.to_ascii_lowercase(), value.clone())).collect();
    headers.push(("apikey".to_owned(), key.to_owned()));
    Asked {
        method: request.method.clone(),
        path: format!("/rest/v1{path}"),
        query: query.to_owned(),
        headers,
        body: Bytes::from(request.body.clone().unwrap_or_default()),
        remote: std::net::IpAddr::from([127, 0, 0, 1]),
    }
}

fn parsed(text: &str, any_order: bool) -> Value {
    let mut value = serde_json::from_str(text).unwrap_or_else(|_| Value::String(text.to_owned()));
    if any_order && let Value::Array(rows) = &mut value {
        rows.sort_by_key(Value::to_string);
    }
    value
}

/// A project on the database of the tests, `shop` the first of its schemas, `[api]` with more lines.
fn project(url: &str, api: &str) -> (tempfile::TempDir, Context) {
    let app = tempfile::tempdir().unwrap();
    let folder = app.path().join("api_maker");
    std::fs::create_dir_all(&folder).unwrap();
    let config = format!(
        "[project]\nname = \"shop\"\n\n[api]\nport = 1\nschemas = [\"shop\", \"public\"]\nmax_rows = 1000\n{api}\n\n[db]\nurl = \"{url}\"\n"
    );
    std::fs::write(folder.join("config.toml"), config).unwrap();
    let context = Context::of_folder(&folder, &|_| None).unwrap();
    (app, context)
}

#[tokio::test]
async fn requests_are_answered_as_postgrest_answered_them() {
    let Ok(url) = std::env::var("AM_TEST_SUPABASE_DB") else { return };
    let (_app, context) = project(&url, "aggregates = true");
    context.sql_script(SCHEMA).await.expect("the schema");
    let now = chrono::Utc::now().timestamp();
    let key = context.keys.publishable[0].clone();
    let mut wrong = Vec::new();
    let mut counted = 0;
    for request in recorded() {
        let reply = handle(&context, &asked(&request, &key), now).await;
        let header = |name: &str| reply.headers.iter().find(|(found, _)| found == name).map(|(_, value)| value.clone());
        let body = String::from_utf8_lossy(&reply.body).into_owned();
        let name = request.name.as_str();
        if ELSEWHERE.iter().any(|(found, _)| *found == name) {
            assert!(reply.status < 300, "{name} is answered here : {} {body}", reply.status);
            continue;
        }
        counted += 1;
        let any_order = ANY_ORDER.contains(&name);
        let mut wanted = parsed(&request.answer, any_order);
        if WITHOUT_HINT.contains(&name) {
            wanted["hint"] = Value::Null;
        }
        let same = reply.status == request.status
            && header("content-range") == request.range
            && header("content-type") == request.media
            && parsed(&body, any_order) == wanted;
        if !same {
            wrong.push(format!(
                "{name} : {} {}\n  wanted {} {:?} {}\n  got    {} {:?} {body}",
                request.method,
                request.path,
                request.status,
                request.range,
                request.answer,
                reply.status,
                header("content-range"),
            ));
        }
    }
    assert!(wrong.is_empty(), "{} of {counted} answers differ :\n{}", wrong.len(), wrong.join("\n"));
    assert!(counted > 200, "{counted} requests were compared");

    // Without aggregate functions (Supabase's default) : each request which holds one is refused, the others are
    // answered the same.
    let (_app, closed) = project(&url, "");
    let key = closed.keys.publishable[0].clone();
    for request in recorded().iter().filter(|request| request.needs_aggregates || request.name.contains("legacy")) {
        let reply = handle(&closed, &asked(request, &key), now).await;
        if request.needs_aggregates {
            assert_eq!(reply.status, 400, "{}", request.name);
            if request.method != "HEAD" {
                let body: Value = serde_json::from_slice(&reply.body).unwrap();
                assert_eq!(body["code"], "PGRST123", "{}", request.name);
                assert_eq!(body["message"], "Use of aggregate functions is not allowed");
            }
        } else {
            assert_eq!(reply.status, request.status, "{}", request.name);
        }
    }

    // The function the project runs before every request, and the settings of the database over the ones of the files.
    let mut cache = closed.reload_schema_cache().await.expect("read").as_ref().clone();
    assert!(cache.settings_of("anon").contains(&("statement_timeout", "3s")), "{:?}", cache.settings_of("anon"));
    assert!(cache.settings_of("anon").contains(&("lock_timeout", "8s")), "PostgREST's own connection has one");
    assert!(!Allowed::of(&closed, &cache).aggregates);
    let mut set = |name: &str, value: &str| {
        cache.settings.push(am_supabase::rest::schema::RoleSetting {
            role: am_supabase::rest::schema::AUTHENTICATOR.to_owned(),
            name: name.to_owned(),
            value: value.to_owned(),
            user: false,
        });
    };
    set("pgrst.db_aggregates_enabled", "true");
    set("pgrst.db_max_rows", "2");
    set("pgrst.db_pre_request", "shop.check_request");
    let allowed = Allowed::of(&closed, &cache);
    assert_eq!((allowed.aggregates, allowed.max_rows), (true, Some(2)));
    assert_eq!(allowed.pre_request.as_deref(), Some("SELECT \"shop\".\"check_request\"()"));
    closed.sql("DROP SCHEMA shop CASCADE", &[]).await.expect("the schema goes");
}

#[tokio::test]
async fn a_change_of_the_database_is_seen_at_once() {
    let Ok(url) = std::env::var("AM_TEST_SUPABASE_DB") else { return };
    let schema = format!("notices_{}", std::process::id());
    let (_app, context) = project(&url, "");
    let context = std::sync::Arc::new(context);
    context.expose(&schema);
    context
        .sql_script(&format!(
            "DROP SCHEMA IF EXISTS {schema} CASCADE; CREATE SCHEMA {schema}; CREATE TABLE {schema}.notes (id int)"
        ))
        .await
        .expect("made");
    context.reload_schema_cache().await.expect("read");
    super::super::notices::listen(&context);
    let columns = |context: &Context| {
        context.schema_cache().table(&schema, "notes").map(|table| table.columns.len()).unwrap_or_default()
    };
    assert_eq!(columns(&context), 1);
    // Until the listener listens, what it would miss is not a failure of it.
    let mut seen = false;
    for round in 0..40 {
        context.sql(&format!("ALTER TABLE {schema}.notes ADD COLUMN c{round} text"), &[]).await.expect("a column");
        context.sql("NOTIFY pgrst, 'reload schema'", &[]).await.expect("said");
        tokio::time::sleep(std::time::Duration::from_millis(250)).await;
        if columns(&context) == round + 2 {
            seen = true;
            break;
        }
    }
    assert!(seen, "the new column is known without a request which names it");
    context.sql(&format!("DROP SCHEMA {schema} CASCADE"), &[]).await.expect("it goes");
}
