//! `/rest/v1` against what PostgREST answered : 295 requests (aggregates, grouping, spreads, orders by embedded tables,
//! computed relationships, functions of every kind, paths into arrays and rows, writes, errors) asked of PostgREST 16.7 on the schema of `testdata/postgrest/shop.sql`, and
//! asked here of the engine, their headers too (`testdata/postgrest/headers.jsonl`). The test needs a database with
//! Supabase's roles (`AM_TEST_SUPABASE_DB`).

use std::collections::BTreeMap;

use serde::Deserialize;
use serde_json::Value;

use super::*;

const SCHEMA: &str = include_str!("testdata/postgrest/shop.sql");
const ANSWERS: &str = include_str!("testdata/postgrest/answers.jsonl");
/// The headers PostgREST 16.7 answered each request of `answers.jsonl` with : asked again on 17 Dec 2026 in the same
/// order (`db-tx-end = commit-allow-override`, as `tx=rollback` needs), which gave the same answers. Their names in small
/// letters ; `Server`, `Date`, `Content-Length` and `Connection` left out.
const HEADERS: &str = include_str!("testdata/postgrest/headers.jsonl");

/// The headers of each request of `answers.jsonl`, by its name.
fn recorded_headers() -> BTreeMap<String, Vec<(String, String)>> {
    #[derive(Deserialize)]
    struct Line {
        name: String,
        headers: Vec<(String, String)>,
    }
    HEADERS
        .lines()
        .map(|line| {
            let read: Line = serde_json::from_str(line).unwrap_or_else(|error| panic!("{error} : {line}"));
            (read.name, read.headers)
        })
        .collect()
}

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
];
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

/// More lines of `[api]` : the project is reached from the Internet, where who has no key is refused.
const ON_THE_INTERNET: &str = "external_url = \"https://shop.example.com\"";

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
    let Some(url) = crate::supabase::test_services::supabase_database() else { return };
    let (_app, context) = project(&url, "aggregates = true");
    context.sql_script(SCHEMA).await.expect("the schema");
    let now = chrono::Utc::now().timestamp();
    let key = context.keys.publishable[0].clone();
    let mut wrong = Vec::new();
    let mut counted = 0;
    let headers = recorded_headers();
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
        let wanted = parsed(&request.answer, any_order);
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
        let theirs = headers.get(name).unwrap_or_else(|| panic!("{name} : no recorded headers"));
        if reply.headers != *theirs {
            wrong.push(format!(
                "{name} : {} {} headers\n  wanted {theirs:?}\n  got    {:?}",
                request.method, request.path, reply.headers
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
    assert!(Allowed::of(&closed, &cache).prepared, "prepared statements unless said, as PostgREST's default");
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
    set("pgrst.db_prepared_statements", "false");
    let allowed = Allowed::of(&closed, &cache);
    assert_eq!((allowed.aggregates, allowed.max_rows), (true, Some(2)));
    assert_eq!(allowed.pre_request.as_deref(), Some("SELECT \"shop\".\"check_request\"()"));
    assert!(!allowed.prepared);
    closed.sql("DROP SCHEMA shop CASCADE", &[]).await.expect("the schema goes");
}

/// The statements of `/rest/v1` are kept prepared on the connections, as PostgREST keeps them : PostgreSQL parses and
/// plans each once. `[api] prepared_statements = false` sends them unnamed (behind a pooler of transactions), and a new
/// read of the schema cache prepares them again.
#[tokio::test]
async fn the_statements_of_the_requests_are_kept_prepared_unless_the_project_says_not_to() {
    let Some(url) = crate::supabase::test_services::supabase_database() else { return };
    let schema = format!("prepared_{}", std::process::id());
    let now = chrono::Utc::now().timestamp();
    for (api, kept) in [("", 1), ("prepared_statements = false", 0)] {
        let (_app, context) = project(&url, api);
        context.expose(&schema);
        context
            .sql_script(&format!(
                "DROP SCHEMA IF EXISTS {schema} CASCADE; CREATE SCHEMA {schema}; \
                 CREATE TABLE {schema}.notes (id int PRIMARY KEY, note text); \
                 INSERT INTO {schema}.notes VALUES (1, 'one'), (2, 'two'); \
                 GRANT USAGE ON SCHEMA {schema} TO anon; GRANT SELECT ON {schema}.notes TO anon"
            ))
            .await
            .expect("made");
        context.reload_schema_cache().await.expect("read");
        let key = context.keys.publishable[0].clone();
        let read = async |id: &str| {
            let target = format!("/rest/v1/notes?select=note&id=eq.{id}");
            let asked = request("GET", &target, &key, None, &[("accept-profile", schema.as_str())], "");
            let reply = handle(&context, &asked, now).await;
            (reply.status, String::from_utf8_lossy(&reply.body).into_owned())
        };
        // What the server keeps for the connection the requests ran on (the last one given back : the next taken).
        let statements = async || {
            let found = context
                .sql("SELECT name FROM pg_prepared_statements WHERE NOT from_sql AND statement LIKE 'WITH pgrst_source%'", &[])
                .await
                .expect("the statements kept");
            found.rows.into_iter().filter_map(|row| row.into_iter().next().flatten()).collect::<Vec<String>>()
        };
        for (id, note) in [("1", "one"), ("2", "two"), ("1", "one")] {
            assert_eq!(read(id).await, (200, format!(r#"[{{"note":"{note}"}}]"#)), "{api}");
        }
        let first = statements().await;
        assert_eq!(first.len(), kept, "{api} : {first:?}");
        // What the database holds is read again : the statements are prepared again, the old ones closed.
        context.reload_schema_cache().await.expect("read");
        assert_eq!(read("2").await, (200, r#"[{"note":"two"}]"#.to_owned()));
        let again = statements().await;
        assert_eq!(again.len(), kept, "{api} : {again:?}");
        assert!(again.iter().all(|name| !first.contains(name)), "{first:?} {again:?}");
        context.sql(&format!("DROP SCHEMA {schema} CASCADE"), &[]).await.expect("the schema goes");
    }
}

#[tokio::test]
async fn a_change_of_the_database_is_seen_at_once() {
    let Some(url) = crate::supabase::test_services::supabase_database() else { return };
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

// ───────────────────────────────────────────── The headers of the errors
//
// What PostgREST 16.7 answered each error with (17 Dec 2026, `public.ecr.aws/supabase/postgrest:v16.7` on
// `supabase/postgres:17.12.0.006` with the baseline), its `Server`, `Date` and `Content-Length` left out, the names in
// small letters : `Proxy-Status` names the code of every error, a refused token is challenged with why, a right the
// anonymous role lacks (and `PT401`) with a bare `Bearer`, a function's own error carries its own headers, and every 503
// says when to ask again (`Retry-After`, first).

/// `Content-Type` of an error.
const JSON: (&str, &str) = ("content-type", "application/json; charset=utf-8");

/// A database nobody answers at : what is refused before the database is asked is answered all the same.
const NOBODY: &str = "postgresql://postgres:postgres@127.0.0.1:1/postgres";

fn b64(text: &str) -> String {
    use base64::Engine as _;
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(text)
}

/// A token signed with HS256 : the header and the claims as they are written.
fn signed(header: &str, claims: &str, secret: &[u8]) -> String {
    use base64::Engine as _;
    use hmac::Mac as _;
    let input = format!("{}.{}", b64(header), b64(claims));
    let mut mac = <hmac::Hmac<sha2::Sha256> as hmac::KeyInit>::new_from_slice(secret).expect("a key");
    mac.update(input.as_bytes());
    format!("{input}.{}", base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(mac.finalize().into_bytes()))
}

/// A request with the project's key, and the user's token when there is one.
fn request(method: &str, target: &str, key: &str, token: Option<&str>, more: &[(&str, &str)], body: &str) -> Asked {
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let mut headers = vec![("apikey".to_owned(), key.to_owned())];
    if let Some(token) = token {
        headers.push(("authorization".to_owned(), format!("Bearer {token}")));
    }
    headers.extend(more.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())));
    Asked {
        method: method.to_owned(),
        path: path.to_owned(),
        query: query.to_owned(),
        headers,
        body: Bytes::from(body.to_owned()),
        remote: std::net::IpAddr::from([127, 0, 0, 1]),
    }
}

/// `/rest/v1`, or `/graphql/v1` as the gateway hands it to PostgREST.
async fn reply_of(context: &Context, asked: &Asked, now: i64) -> Reply {
    if crate::supabase::graphql::is_path(&asked.path) {
        crate::supabase::graphql::handle(context, asked, now).await
    } else {
        handle(context, asked, now).await
    }
}

/// The headers of an answer.
type Headers = Vec<(String, String)>;

fn owned(headers: &[(&str, &str)]) -> Headers {
    headers.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect()
}

fn header<'a>(reply: &'a Reply, name: &str) -> Option<&'a str> {
    reply.headers.iter().find(|(found, _)| found == name).map(|(_, value)| value.as_str())
}

#[tokio::test]
async fn refused_tokens_are_answered_with_postgrest_s_headers() {
    let (_app, context) = project(NOBODY, ON_THE_INTERNET);
    let now = chrono::Utc::now().timestamp();
    let key = context.keys.publishable[0].clone();
    let secret = context.keys.jwt_secret.as_bytes();
    let hs256 = r#"{"alg":"HS256","typ":"JWT"}"#;
    let claims =
        |more: &str| format!(r#"{{"sub":"user-1","role":"authenticated","aud":"authenticated","iat":{now}{more}}}"#);
    let token = |more: &str| signed(hs256, &claims(more), secret);
    let expired = token(&format!(r#","exp":{}"#, now - 3600));
    let none = format!("{}.{}.", b64(r#"{"alg":"none","typ":"JWT"}"#), b64(&claims("")));
    let challenge = |why: &str| format!(r#"Bearer error="invalid_token", error_description="{why}""#);
    let cases: Vec<(&str, Asked, &str, String)> = vec![
        (
            "one part",
            request("GET", "/rest/v1/notes", &key, Some("abc"), &[], ""),
            "PGRST301",
            challenge("Expected 3 parts in JWT; got 1"),
        ),
        (
            "two parts",
            request("GET", "/rest/v1/notes", &key, Some("abc.def"), &[], ""),
            "PGRST301",
            challenge("Expected 3 parts in JWT; got 2"),
        ),
        (
            "garbage",
            request("GET", "/rest/v1/notes", &key, Some("abc.def.ghi"), &[], ""),
            "PGRST301",
            challenge("JWT cryptographic operation failed"),
        ),
        (
            "alg none",
            request("GET", "/rest/v1/notes", &key, Some(&none), &[], ""),
            "PGRST301",
            challenge("Wrong or unsupported encoding algorithm"),
        ),
        (
            "another secret",
            request(
                "GET",
                "/rest/v1/notes",
                &key,
                Some(&signed(hs256, &claims(""), b"another-secret-another-secret-another-secret")),
                &[],
                "",
            ),
            "PGRST301",
            challenge("No suitable key or wrong key type"),
        ),
        (
            "a key id nobody has",
            request(
                "GET",
                "/rest/v1/notes",
                &key,
                Some(&signed(r#"{"alg":"HS256","kid":"nobody","typ":"JWT"}"#, &claims(""), secret)),
                &[],
                "",
            ),
            "PGRST301",
            challenge("No suitable key or wrong key type"),
        ),
        (
            "expired",
            request("GET", "/rest/v1/notes", &key, Some(&expired), &[], ""),
            "PGRST303",
            challenge("JWT expired"),
        ),
        (
            "not yet valid",
            request("GET", "/rest/v1/notes", &key, Some(&token(&format!(r#","nbf":{}"#, now + 3600))), &[], ""),
            "PGRST303",
            challenge("JWT not yet valid"),
        ),
        (
            "issued in the future",
            request(
                "GET",
                "/rest/v1/notes",
                &key,
                Some(&signed(
                    hs256,
                    &format!(r#"{{"sub":"user-1","role":"authenticated","iat":{}}}"#, now + 3600),
                    secret,
                )),
                &[],
                "",
            ),
            "PGRST303",
            challenge("JWT issued at future"),
        ),
        (
            "exp is a text",
            request("GET", "/rest/v1/notes", &key, Some(&token(r#","exp":"soon""#)), &[], ""),
            "PGRST303",
            challenge("The JWT 'exp' claim must be a number"),
        ),
        (
            "claims are an array",
            request("GET", "/rest/v1/notes", &key, Some(&signed(hs256, "[1,2]", secret)), &[], ""),
            "PGRST303",
            challenge("Parsing claims failed"),
        ),
        (
            "expired, HEAD",
            request("HEAD", "/rest/v1/notes", &key, Some(&expired), &[], ""),
            "PGRST303",
            challenge("JWT expired"),
        ),
        (
            "expired, a function",
            request("POST", "/rest/v1/rpc/raise_plain", &key, Some(&expired), &[], ""),
            "PGRST303",
            challenge("JWT expired"),
        ),
        (
            "expired, GraphQL",
            request(
                "POST",
                "/graphql/v1",
                &key,
                Some(&expired),
                &[("content-type", "application/json")],
                r#"{"query":"{ __typename }"}"#,
            ),
            "PGRST303",
            challenge("JWT expired"),
        ),
        (
            "expired, and a bad filter",
            request("GET", "/rest/v1/notes?id=nope.1", &key, Some(&expired), &[], ""),
            "PGRST303",
            challenge("JWT expired"),
        ),
    ];
    for (name, asked, code, why) in cases {
        let reply = reply_of(&context, &asked, now).await;
        assert_eq!(reply.status, 401, "{name} : {}", String::from_utf8_lossy(&reply.body));
        let proxy = format!("PostgREST; error={code}");
        assert_eq!(reply.headers, owned(&[JSON, ("proxy-status", &proxy), ("www-authenticate", &why)]), "{name}");
        let body: Value = serde_json::from_slice(&reply.body).unwrap();
        assert_eq!(body["code"], code, "{name}");
    }

    // An error of the gateway (no code), which Realtime answers in this shape, is no answer of PostgREST.
    let gateway = Reply::of_error(&am_supabase::rest::error::ApiError::new(401, "", "No API key found in request"));
    assert_eq!(gateway.headers, owned(&[JSON, ("www-authenticate", "Bearer")]));
    // The gateway's own refusals carry none of PostgREST's headers. `OPTIONS` without a key is one too : what the
    // database holds is not told to who has no key.
    for method in ["GET", "OPTIONS"] {
        let keyless = Asked { headers: Vec::new(), ..request(method, "/rest/v1/notes", &key, None, &[], "") };
        let refused = handle(&context, &keyless, now).await;
        assert_eq!((refused.status, refused.headers), (401, owned(&[JSON])), "{method}");
    }
}

/// The gateway of a local Supabase asks nobody for a key : a request without one is anybody's.
#[tokio::test]
async fn a_local_project_answers_who_has_no_key_as_anon() {
    let Some(url) = crate::supabase::test_services::supabase_database() else { return };
    let (_app, context) = project(&url, "");
    let now = chrono::Utc::now().timestamp();
    let key = context.keys.publishable[0].clone();
    let sql = "CREATE SCHEMA IF NOT EXISTS keyless ; CREATE OR REPLACE FUNCTION public.keyless_who() RETURNS text \
               LANGUAGE sql STABLE AS $$ SELECT current_user || ' ' || current_setting('request.jwt.claims') $$";
    context.sql_script(sql).await.expect("the function");
    context.reload_schema_cache().await.expect("read");
    let who = || request("GET", "/rest/v1/rpc/keyless_who", &key, None, &[("accept-profile", "public")], "");
    let reply =
        handle(&context, &Asked { headers: vec![("accept-profile".to_owned(), "public".to_owned())], ..who() }, now)
            .await;
    let said = String::from_utf8_lossy(&reply.body).into_owned();
    assert_eq!((reply.status, said.as_str()), (200, r#""anon {\"role\":\"anon\"}""#));
    // A key which is wrong is refused there too.
    let wrong = Asked { headers: vec![("apikey".to_owned(), "nope".to_owned())], ..who() };
    assert_eq!(handle(&context, &wrong, now).await.status, 401);
    context.sql_script("DROP FUNCTION public.keyless_who() ; DROP SCHEMA keyless").await.expect("it goes");
}

#[tokio::test]
async fn a_503_says_when_to_ask_again_as_postgrest_says_it() {
    // The database does not answer : every request PostgREST answers is a 503.
    let (_app, context) = project(NOBODY, ON_THE_INTERNET);
    let now = chrono::Utc::now().timestamp();
    let key = context.keys.publishable[0].clone();
    let read = || request("GET", "/rest/v1/notes", &key, None, &[], "");
    let mut said = Vec::new();
    for _ in 0..7 {
        let reply = handle(&context, &read(), now).await;
        assert_eq!(reply.status, 503, "{}", String::from_utf8_lossy(&reply.body));
        let body: Value = serde_json::from_slice(&reply.body).unwrap();
        // As PostgREST 16.7 answers a database it never reached : no details.
        assert_eq!(
            body,
            serde_json::json!({ "code": "PGRST002", "details": null, "hint": null, "message": "Could not query the database for the schema cache. Retrying." })
        );
        let proxy = format!("PostgREST; error={}", body["code"].as_str().unwrap_or_default());
        let first = reply.headers.first().cloned().unwrap_or_default();
        assert_eq!(first.0, "retry-after", "first, as PostgREST puts it");
        assert_eq!(reply.headers[1..], owned(&[JSON, ("proxy-status", &proxy)]));
        said.push(first.1);
    }
    // It doubles at each 503 in a row, up to 32.
    assert_eq!(said, ["1", "2", "4", "8", "16", "32", "32"]);
    let retry = |reply: &Reply| header(reply, "retry-after").map(str::to_owned);
    // The gateway's refusal never reaches PostgREST : the next 503 goes on.
    let keyless = Asked { headers: Vec::new(), ..read() };
    let refused = handle(&context, &keyless, now).await;
    assert_eq!((refused.status, retry(&refused)), (401, None));
    assert_eq!(retry(&handle(&context, &read(), now).await).as_deref(), Some("32"));
    // Any other answer of PostgREST starts it again : a refused token, a profile which names no exposed schema.
    let expired = signed(
        r#"{"alg":"HS256","typ":"JWT"}"#,
        &format!(r#"{{"role":"authenticated","exp":{}}}"#, now - 3600),
        context.keys.jwt_secret.as_bytes(),
    );
    let reply = handle(&context, &request("GET", "/rest/v1/notes", &key, Some(&expired), &[], ""), now).await;
    assert_eq!((reply.status, retry(&reply)), (401, None));
    assert_eq!(retry(&handle(&context, &read(), now).await).as_deref(), Some("1"));
    assert_eq!(retry(&handle(&context, &read(), now).await).as_deref(), Some("2"));
    // `OPTIONS` needs what the database holds too : the next 503 of the row.
    let options = handle(&context, &request("OPTIONS", "/rest/v1/notes", &key, None, &[], ""), now).await;
    assert_eq!((options.status, retry(&options).as_deref()), (503, Some("4")));
    let profile = request("GET", "/rest/v1/notes", &key, None, &[("accept-profile", "nope")], "");
    let refused = handle(&context, &profile, now).await;
    assert_eq!((refused.status, retry(&refused)), (406, None));
    assert_eq!(retry(&handle(&context, &read(), now).await).as_deref(), Some("1"));
}

#[tokio::test]
async fn errors_are_answered_with_postgrest_s_headers() {
    let Some(url) = crate::supabase::test_services::supabase_database() else { return };
    let schema = format!("headers_{}", std::process::id());
    let app = tempfile::tempdir().unwrap();
    let folder = app.path().join("api_maker");
    std::fs::create_dir_all(&folder).unwrap();
    let config = format!(
        "[project]\nname = \"headers\"\n\n[api]\nport = 1\nschemas = [\"{schema}\"]\n\n[db]\nurl = \"{url}\"\n"
    );
    std::fs::write(folder.join("config.toml"), config).unwrap();
    let context = Context::of_folder(&folder, &|_| None).unwrap();
    let raise = |name: &str, body: &str| {
        format!("CREATE FUNCTION {schema}.{name}() RETURNS void LANGUAGE plpgsql AS $$ BEGIN {body}; END $$;")
    };
    let pgrst = |name: &str, message: &str, detail: &str| {
        raise(name, &format!("RAISE SQLSTATE 'PGRST' USING MESSAGE = '{message}', DETAIL = '{detail}'"))
    };
    context
        .sql_script(&[
            format!("DROP SCHEMA IF EXISTS {schema} CASCADE; CREATE SCHEMA {schema};"),
            format!("GRANT USAGE ON SCHEMA {schema} TO anon, authenticated, service_role;"),
            format!(
                "CREATE TABLE {schema}.notes (id bigint GENERATED BY DEFAULT AS IDENTITY PRIMARY KEY, \
                 owner text NOT NULL DEFAULT (auth.jwt() ->> 'sub'), note text NOT NULL UNIQUE);"
            ),
            format!("ALTER TABLE {schema}.notes ENABLE ROW LEVEL SECURITY;"),
            format!("CREATE POLICY \"read all\" ON {schema}.notes FOR SELECT TO anon, authenticated USING (true);"),
            format!(
                "CREATE POLICY \"own insert\" ON {schema}.notes FOR INSERT TO authenticated \
                 WITH CHECK (owner = auth.jwt() ->> 'sub');"
            ),
            format!("GRANT SELECT, INSERT, UPDATE, DELETE ON {schema}.notes TO anon, authenticated, service_role;"),
            format!("GRANT USAGE, SELECT ON ALL SEQUENCES IN SCHEMA {schema} TO anon, authenticated, service_role;"),
            format!("INSERT INTO {schema}.notes (owner, note) VALUES ('user-1', 'one'), ('user-2', 'two'), ('user-1', 'three');"),
            format!("CREATE TABLE {schema}.hidden_things (id int PRIMARY KEY);"),
            raise("raise_plain", "RAISE EXCEPTION 'plain failure'"),
            raise("raise_pt401", "RAISE EXCEPTION 'need login' USING ERRCODE = 'PT401'"),
            raise("raise_pt403", "RAISE EXCEPTION 'go away' USING ERRCODE = 'PT403'"),
            raise("raise_53000", "RAISE EXCEPTION 'busy' USING ERRCODE = '53000'"),
            raise("raise_pt503", "RAISE EXCEPTION 'later' USING ERRCODE = 'PT503'"),
            pgrst("raise_pgrst", r#"{"code":"123","message":"Payment Required"}"#, r#"{"status":402,"headers":{"X-Powered-By":"Nerd Rage"}}"#),
            pgrst("raise_pgrst_401", r#"{"code":"abc","message":"Who are you"}"#, r#"{"status":401,"headers":{}}"#),
            pgrst("raise_pgrst_503", r#"{"code":"x1","message":"later"}"#, r#"{"status":503,"headers":{"Retry-After":"9"}}"#),
            pgrst("raise_pgrst_503_bare", r#"{"code":"x2","message":"later"}"#, r#"{"status":503,"headers":{}}"#),
            pgrst("bad_pgrst", "nope", r#"{"status":402,"headers":{}}"#),
            format!("GRANT EXECUTE ON ALL FUNCTIONS IN SCHEMA {schema} TO anon, authenticated;"),
        ]
        .join("\n"))
        .await
        .expect("the schema");
    let now = chrono::Utc::now().timestamp();
    let key = context.keys.publishable[0].clone();
    let user = signed(
        r#"{"alg":"HS256","typ":"JWT"}"#,
        &format!(r#"{{"sub":"user-1","role":"authenticated","aud":"authenticated","iat":{now},"exp":{}}}"#, now + 3600),
        context.keys.jwt_secret.as_bytes(),
    );
    let user = Some(user.as_str());
    let as_json = [("content-type", "application/json")];
    let proxy = |code: &str| format!("PostgREST; error={code}");
    // Each request, the status, and the headers PostgREST answered it with.
    let cases: Vec<(&str, Asked, u16, Headers)> = vec![
        (
            "PGRST100 bad filter",
            request("GET", "/rest/v1/notes?id=nope.1", &key, None, &[], ""),
            400,
            owned(&[JSON, ("proxy-status", &proxy("PGRST100"))]),
        ),
        (
            "PGRST205 missing table",
            request("GET", "/rest/v1/nope", &key, None, &[], ""),
            404,
            owned(&[JSON, ("proxy-status", &proxy("PGRST205"))]),
        ),
        (
            "PGRST116 singular",
            request("GET", "/rest/v1/notes", &key, None, &[("accept", "application/vnd.pgrst.object+json")], ""),
            406,
            owned(&[JSON, ("proxy-status", &proxy("PGRST116"))]),
        ),
        (
            "PGRST106 bad schema",
            request("GET", "/rest/v1/notes", &key, None, &[("accept-profile", "nope")], ""),
            406,
            owned(&[JSON, ("proxy-status", &proxy("PGRST106"))]),
        ),
        (
            "PGRST107 media",
            request("GET", "/rest/v1/notes", &key, None, &[("accept", "text/nope")], ""),
            406,
            owned(&[JSON, ("proxy-status", &proxy("PGRST107"))]),
        ),
        (
            "PGRST125 bad path",
            request("GET", "/rest/v1/a/b", &key, None, &[], ""),
            404,
            owned(&[JSON, ("proxy-status", &proxy("PGRST125"))]),
        ),
        (
            "PGRST204 unknown column",
            request(
                "POST",
                "/rest/v1/notes",
                &key,
                None,
                &[as_json[0], ("prefer", "missing=default")],
                r#"{"nope":1}"#,
            ),
            400,
            owned(&[JSON, ("proxy-status", &proxy("PGRST204"))]),
        ),
        (
            "PGRST102 invalid body",
            request("POST", "/rest/v1/notes", &key, None, &as_json, "{nope"),
            400,
            owned(&[JSON, ("proxy-status", &proxy("PGRST102"))]),
        ),
        (
            "PGRST122 strict preferences",
            request("GET", "/rest/v1/notes", &key, None, &[("prefer", "handling=strict, bogus=1")], ""),
            400,
            owned(&[JSON, ("proxy-status", &proxy("PGRST122"))]),
        ),
        (
            "PGRST200 no relationship",
            request("GET", "/rest/v1/notes?select=*,hidden_things(*)", &key, None, &[], ""),
            400,
            owned(&[JSON, ("proxy-status", &proxy("PGRST200"))]),
        ),
        (
            "PGRST105 filters of a PUT",
            request("PUT", "/rest/v1/notes?note=eq.one", &key, None, &as_json, r#"{"id":1,"note":"one"}"#),
            405,
            owned(&[JSON, ("proxy-status", &proxy("PGRST105"))]),
        ),
        (
            "PGRST202 no function",
            request("POST", "/rest/v1/rpc/nope", &key, None, &[], ""),
            404,
            owned(&[JSON, ("proxy-status", &proxy("PGRST202"))]),
        ),
        (
            "PGRST117 method",
            request("TRACE", "/rest/v1/notes", &key, None, &[], ""),
            405,
            owned(&[JSON, ("proxy-status", &proxy("PGRST117"))]),
        ),
        (
            "21000 a delete of every row",
            request("DELETE", "/rest/v1/notes", &key, None, &[], ""),
            400,
            owned(&[JSON, ("proxy-status", &proxy("21000"))]),
        ),
        (
            "42501 a policy, anonymous",
            request("POST", "/rest/v1/notes", &key, None, &as_json, r#"{"owner":"x","note":"a"}"#),
            401,
            owned(&[JSON, ("proxy-status", &proxy("42501")), ("www-authenticate", "Bearer")]),
        ),
        (
            "42501 a policy, a user",
            request("POST", "/rest/v1/notes", &key, user, &as_json, r#"{"owner":"someone-else","note":"b"}"#),
            403,
            owned(&[JSON, ("proxy-status", &proxy("42501"))]),
        ),
        (
            "23505 unique",
            request("POST", "/rest/v1/notes", &key, user, &as_json, r#"{"note":"one"}"#),
            409,
            owned(&[JSON, ("proxy-status", &proxy("23505"))]),
        ),
        (
            "22P02 bad input",
            request("GET", "/rest/v1/notes?id=eq.abc", &key, None, &[], ""),
            400,
            owned(&[JSON, ("proxy-status", &proxy("22P02"))]),
        ),
        (
            "P0001 raise",
            request("POST", "/rest/v1/rpc/raise_plain", &key, None, &[], ""),
            400,
            owned(&[JSON, ("proxy-status", &proxy("P0001"))]),
        ),
        (
            "PT401 raise",
            request("POST", "/rest/v1/rpc/raise_pt401", &key, None, &[], ""),
            401,
            // (`:reason` : the words beside the status, which are the message here.)
            owned(&[
                JSON,
                ("proxy-status", &proxy("PT401")),
                ("www-authenticate", "Bearer"),
                (":reason", "need login"),
            ]),
        ),
        (
            "PT403 raise",
            request("POST", "/rest/v1/rpc/raise_pt403", &key, None, &[], ""),
            403,
            owned(&[JSON, ("proxy-status", &proxy("PT403")), (":reason", "go away")]),
        ),
        (
            "PGRST raise of 402",
            request("POST", "/rest/v1/rpc/raise_pgrst", &key, None, &[], ""),
            402,
            owned(&[JSON, ("proxy-status", &proxy("123")), ("x-powered-by", "Nerd Rage")]),
        ),
        (
            "PGRST raise of 401",
            request("POST", "/rest/v1/rpc/raise_pgrst_401", &key, None, &[], ""),
            401,
            owned(&[JSON, ("proxy-status", &proxy("abc"))]),
        ),
        (
            "PGRST121 a raise it can not read",
            request("POST", "/rest/v1/rpc/bad_pgrst", &key, None, &[], ""),
            500,
            owned(&[JSON, ("proxy-status", &proxy("PGRST121"))]),
        ),
        // 503s in a row : `Retry-After` doubles.
        (
            "53000 raise",
            request("POST", "/rest/v1/rpc/raise_53000", &key, None, &[], ""),
            503,
            owned(&[("retry-after", "1"), JSON, ("proxy-status", &proxy("53000"))]),
        ),
        (
            "PT503 raise",
            request("POST", "/rest/v1/rpc/raise_pt503", &key, None, &[], ""),
            503,
            owned(&[("retry-after", "2"), JSON, ("proxy-status", &proxy("PT503")), (":reason", "later")]),
        ),
        (
            "PGRST raise of 503 with its Retry-After",
            request("POST", "/rest/v1/rpc/raise_pgrst_503", &key, None, &[], ""),
            503,
            owned(&[("retry-after", "4"), JSON, ("proxy-status", &proxy("x1")), ("retry-after", "9")]),
        ),
        (
            "PGRST raise of 503",
            request("POST", "/rest/v1/rpc/raise_pgrst_503_bare", &key, None, &[], ""),
            503,
            owned(&[("retry-after", "8"), JSON, ("proxy-status", &proxy("x2"))]),
        ),
        // Any other answer starts again.
        (
            "PGRST205 after 503s",
            request("HEAD", "/rest/v1/nope", &key, None, &[], ""),
            404,
            owned(&[JSON, ("proxy-status", &proxy("PGRST205"))]),
        ),
        (
            "53000 raise again",
            request("POST", "/rest/v1/rpc/raise_53000", &key, None, &[], ""),
            503,
            owned(&[("retry-after", "1"), JSON, ("proxy-status", &proxy("53000"))]),
        ),
    ];
    let mut wrong = Vec::new();
    for (name, asked, status, wanted) in cases {
        let reply = handle(&context, &asked, now).await;
        if (reply.status, &reply.headers) != (status, &wanted) {
            wrong.push(format!(
                "{name} : {} {:?} {}\n  wanted {status} {wanted:?}",
                reply.status,
                reply.headers,
                String::from_utf8_lossy(&reply.body)
            ));
        }
    }
    // An answer which is no error has none of them, and neither has a range past the rows : PostgREST answers it as
    // it answers rows.
    for (name, asked, status) in [
        ("rows", request("GET", "/rest/v1/notes?order=id", &key, user, &[], ""), 200),
        (
            "a range past the rows",
            request("GET", "/rest/v1/notes?offset=100", &key, None, &[("prefer", "count=exact")], ""),
            416,
        ),
    ] {
        let reply = handle(&context, &asked, now).await;
        let theirs = ["proxy-status", "www-authenticate", "retry-after"].map(|found| header(&reply, found));
        if reply.status != status || theirs.iter().any(Option::is_some) {
            wrong.push(format!("{name} : {} {:?}", reply.status, reply.headers));
        }
    }
    context.sql(&format!("DROP SCHEMA {schema} CASCADE"), &[]).await.expect("it goes");
    assert!(wrong.is_empty(), "{} answers differ :\n{}", wrong.len(), wrong.join("\n"));
}

/// A case of [`answers_carry_postgrest_s_headers`] : its name, the project it is asked of (`true` : the one with a single
/// schema), the request, then the status, the headers and the body PostgREST 16.7 answered (`None` : the body is not
/// compared).
type Case = (&'static str, bool, Asked, u16, Headers, Option<Value>);

/// The answers PostgREST 16.7 gave (17 Dec 2026, `public.ecr.aws/supabase/postgrest:v16.7`, schemas `public,
/// graphql_public`, and a second instance with `public` alone), asked here in the same order on the same tables : the
/// headers of rows and of writes (`Content-Location`, `Location`, `Content-Profile`, `Preference-Applied`, `Vary`), a range
/// past the rows (`416`, `PGRST103`), a profile no schema has (`PGRST106`), `OPTIONS`, the preferences PostgREST 16.7
/// knows and follows, a database which does not answer (`PGRST000`). `tx` is said as with `db-tx-end =
/// commit-allow-override`, which the engine follows.
#[tokio::test]
async fn answers_carry_postgrest_s_headers() {
    let Some(url) = crate::supabase::test_services::supabase_database() else { return };
    let schema = format!("answers_{}", std::process::id());
    // Every project of the test takes the same key.
    const KEY: &str = "sb_publishable_answers_of_the_test";
    let made = |schemas: &str, database: &str| {
        let app = tempfile::tempdir().unwrap();
        let folder = app.path().join("api_maker");
        std::fs::create_dir_all(&folder).unwrap();
        let config = format!(
            "[project]\nname = \"answers\"\n\n[api]\nport = 1\nschemas = [{schemas}]\n\n[db]\nurl = \"{database}\"\n"
        );
        std::fs::write(folder.join("config.toml"), config).unwrap();
        let context =
            Context::of_folder(&folder, &|name| (name == "SUPABASE_PUBLISHABLE_KEY").then(|| KEY.to_owned())).unwrap();
        (app, context)
    };
    let both = format!("\"{schema}\", \"public\"");
    let (_two, context) = made(&both, &url);
    let (_one, alone) = made(&format!("\"{schema}\""), &url);
    context
        .sql_script(
            &[
                format!("DROP SCHEMA IF EXISTS {schema} CASCADE; CREATE SCHEMA {schema};"),
                format!("GRANT USAGE ON SCHEMA {schema} TO anon, authenticated, service_role;"),
                format!("CREATE TABLE {schema}.items (id serial PRIMARY KEY, note text UNIQUE, n int);"),
                format!("CREATE TABLE {schema}.pairs (a int, b int, note text, PRIMARY KEY (a, b));"),
                format!("CREATE TABLE {schema}.\"odd name\" (id int PRIMARY KEY);"),
                format!("CREATE TABLE {schema}.tags (name text PRIMARY KEY, n int);"),
                format!("CREATE TABLE {schema}.one_row (id int PRIMARY KEY, name text);"),
                format!("CREATE TABLE {schema}.empty_things (id int PRIMARY KEY);"),
                format!("CREATE TABLE {schema}.nokey (a int, b text);"),
                format!("CREATE VIEW {schema}.items_sum AS SELECT count(*) AS c FROM {schema}.items;"),
                format!("INSERT INTO {schema}.items (note) VALUES ('a1'), ('a2'), ('a3');"),
                format!("INSERT INTO {schema}.one_row VALUES (1, 'only');"),
                format!("INSERT INTO {schema}.tags VALUES ('t1', 1), ('t2', 2), ('t3', 3);"),
                format!(
                    "CREATE FUNCTION {schema}.add(a int, b int) RETURNS int LANGUAGE sql IMMUTABLE AS $$ SELECT a + b $$;"
                ),
                format!("CREATE FUNCTION {schema}.nothing() RETURNS void LANGUAGE sql AS $$ SELECT $$;"),
                format!(
                    "CREATE FUNCTION {schema}.stable_set() RETURNS SETOF {schema}.tags LANGUAGE sql STABLE AS $$ SELECT * FROM {schema}.tags $$;"
                ),
                format!("CREATE FUNCTION {schema}.echo_one(json) RETURNS json LANGUAGE sql IMMUTABLE AS $$ SELECT $1 $$;"),
                format!("GRANT ALL ON ALL TABLES IN SCHEMA {schema} TO anon, authenticated, service_role;"),
                format!("GRANT USAGE, SELECT ON ALL SEQUENCES IN SCHEMA {schema} TO anon, authenticated, service_role;"),
                format!("GRANT EXECUTE ON ALL FUNCTIONS IN SCHEMA {schema} TO anon, authenticated;"),
            ]
            .join("\n"),
        )
        .await
        .expect("the schema");
    let now = chrono::Utc::now().timestamp();
    let ask = |method: &str, target: &str, more: &[(&str, &str)], body: &str| {
        request(method, &format!("/rest/v1{target}"), KEY, None, more, body)
    };
    let s = schema.as_str();
    const CSV: (&str, &str) = ("content-type", "text/csv; charset=utf-8");
    let profile = ("content-profile", s);
    let vary = ("vary", "Accept, Prefer, Range");
    let applied = |said: &'static str| ("preference-applied", said);
    let json = [("content-type", "application/json")];
    let error = |code: &str| owned(&[JSON, ("proxy-status", &format!("PostgREST; error={code}"))]);
    let past = |offset: u64, total: i64| {
        Some(
            serde_json::json!({ "code": "PGRST103", "details": format!("An offset of {offset} was requested, but there are only {total} rows."), "hint": null, "message": "Requested range not satisfiable" }),
        )
    };
    let no_schema = |named: &str| {
        Some(
            serde_json::json!({ "code": "PGRST106", "details": null, "hint": format!("Only the following schemas are exposed: {s}, public"), "message": format!("Invalid schema: {named}") }),
        )
    };
    let options = |allow: &str| owned(&[("access-control-allow-origin", "*"), ("allow", allow), vary]);
    let cases: Vec<Case> = vec![
        // Rows.
        (
            "read",
            false,
            ask("GET", "/items?id=eq.1", &[], ""),
            200,
            owned(&[("content-range", "0-0/*"), ("content-location", "/items?id=eq.1"), JSON, profile, vary]),
            None,
        ),
        (
            "read counted",
            false,
            ask("GET", "/items?id=eq.1", &[("prefer", "count=exact")], ""),
            200,
            owned(&[
                ("content-range", "0-0/1"),
                ("content-location", "/items?id=eq.1"),
                JSON,
                profile,
                applied("count=exact"),
                vary,
            ]),
            None,
        ),
        (
            "the first count",
            false,
            ask("GET", "/items?id=eq.1", &[("prefer", "count=exact, count=planned")], ""),
            200,
            owned(&[
                ("content-range", "0-0/1"),
                ("content-location", "/items?id=eq.1"),
                JSON,
                profile,
                applied("count=exact"),
                vary,
            ]),
            None,
        ),
        (
            "read with handling, timezone, tx",
            false,
            ask("GET", "/items?id=eq.1", &[("prefer", "handling=strict, timezone=UTC, tx=commit")], ""),
            200,
            owned(&[
                ("content-range", "0-0/*"),
                ("content-location", "/items?id=eq.1"),
                JSON,
                profile,
                applied("tx=commit, handling=strict, timezone=UTC"),
                vary,
            ]),
            None,
        ),
        (
            "read with return",
            false,
            ask("GET", "/items?id=eq.1", &[("prefer", "return=representation")], ""),
            200,
            owned(&[("content-range", "0-0/*"), ("content-location", "/items?id=eq.1"), JSON, profile, vary]),
            None,
        ),
        (
            "head counted",
            false,
            ask("HEAD", "/items?id=eq.1", &[("prefer", "count=exact")], ""),
            200,
            owned(&[
                ("content-range", "0-0/1"),
                ("content-location", "/items?id=eq.1"),
                JSON,
                profile,
                applied("count=exact"),
                vary,
            ]),
            None,
        ),
        (
            "offset past the rows, no count",
            false,
            ask("GET", "/items?offset=1000", &[], ""),
            200,
            owned(&[("content-range", "*/*"), ("content-location", "/items?offset=1000"), JSON, profile, vary]),
            Some(serde_json::json!([])),
        ),
        (
            "offset past the rows",
            false,
            ask("GET", "/items?offset=1000", &[("prefer", "count=exact")], ""),
            416,
            owned(&[
                ("content-range", "*/3"),
                ("content-location", "/items?offset=1000"),
                JSON,
                profile,
                applied("count=exact"),
                vary,
            ]),
            past(1000, 3),
        ),
        (
            "head past the rows",
            false,
            ask("HEAD", "/items?offset=1000", &[("prefer", "count=exact")], ""),
            416,
            owned(&[
                ("content-range", "*/3"),
                ("content-location", "/items?offset=1000"),
                JSON,
                profile,
                applied("count=exact"),
                vary,
            ]),
            None,
        ),
        (
            "offset at the end",
            false,
            ask("GET", "/one_row?offset=1", &[("prefer", "count=exact")], ""),
            206,
            owned(&[
                ("content-range", "*/1"),
                ("content-location", "/one_row?offset=1"),
                JSON,
                profile,
                applied("count=exact"),
                vary,
            ]),
            None,
        ),
        (
            "past no rows",
            false,
            ask("GET", "/empty_things?offset=1", &[("prefer", "count=exact")], ""),
            416,
            owned(&[
                ("content-range", "*/0"),
                ("content-location", "/empty_things?offset=1"),
                JSON,
                profile,
                applied("count=exact"),
                vary,
            ]),
            past(1, 0),
        ),
        (
            "past the rows in CSV",
            false,
            ask("GET", "/one_row?offset=5", &[("accept", "text/csv"), ("prefer", "count=exact")], ""),
            416,
            owned(&[
                ("content-range", "*/1"),
                ("content-location", "/one_row?offset=5"),
                CSV,
                profile,
                applied("count=exact"),
                vary,
            ]),
            past(5, 1),
        ),
        (
            "a range past the rows",
            false,
            ask("GET", "/one_row", &[("range", "2-3"), ("prefer", "count=exact")], ""),
            416,
            owned(&[
                ("content-range", "*/1"),
                ("content-location", "/one_row"),
                JSON,
                profile,
                applied("count=exact"),
                vary,
            ]),
            past(2, 1),
        ),
        (
            "two values of one name",
            false,
            ask("GET", "/items?id=gt.1&id=lt.3", &[], ""),
            200,
            owned(&[("content-range", "0-0/*"), ("content-location", "/items?id=gt.1,lt.3"), JSON, profile, vary]),
            None,
        ),
        (
            "a plus",
            false,
            ask("GET", "/items?note=eq.a+b", &[], ""),
            200,
            owned(&[("content-range", "*/*"), ("content-location", "/items?note=eq.a%20b"), JSON, profile, vary]),
            None,
        ),
        (
            "a name with a space",
            false,
            ask("GET", "/odd%20name", &[], ""),
            200,
            owned(&[("content-range", "*/*"), ("content-location", "/odd name"), JSON, profile, vary]),
            None,
        ),
        // Profiles.
        (
            "no such schema",
            false,
            ask("GET", "/items?id=eq.1", &[("accept-profile", "nope")], ""),
            406,
            error("PGRST106"),
            no_schema("nope"),
        ),
        (
            "an empty profile",
            false,
            ask("GET", "/items?id=eq.1", &[("accept-profile", "")], ""),
            406,
            error("PGRST106"),
            no_schema(""),
        ),
        (
            "Content-Profile of a read",
            false,
            ask("GET", "/items?id=eq.1", &[("content-profile", "nope")], ""),
            200,
            owned(&[("content-range", "0-0/*"), ("content-location", "/items?id=eq.1"), JSON, profile, vary]),
            None,
        ),
        (
            "Content-Profile of a delete",
            false,
            ask("DELETE", "/items?note=eq.zz", &[("content-profile", "nope")], ""),
            406,
            error("PGRST106"),
            no_schema("nope"),
        ),
        (
            "Accept-Profile of a delete",
            false,
            ask("DELETE", "/items?note=eq.zz", &[("accept-profile", "nope")], ""),
            204,
            owned(&[("content-range", "*/*"), vary]),
            None,
        ),
        // Writes.
        (
            "insert",
            false,
            ask("POST", "/items", &json, r#"{"note":"w1"}"#),
            201,
            owned(&[("content-range", "*/*"), vary]),
            None,
        ),
        (
            "insert minimal",
            false,
            ask("POST", "/items", &[json[0], ("prefer", "return=minimal")], r#"{"note":"w2"}"#),
            201,
            owned(&[("content-range", "*/*"), applied("return=minimal"), vary]),
            None,
        ),
        (
            "insert headers-only",
            false,
            ask("POST", "/items", &[json[0], ("prefer", "return=headers-only")], r#"{"note":"w3"}"#),
            201,
            owned(&[("location", "/items?id=eq.6"), ("content-range", "*/*"), applied("return=headers-only"), vary]),
            None,
        ),
        (
            "insert representation",
            false,
            ask("POST", "/items", &[json[0], ("prefer", "return=representation")], r#"{"note":"w4"}"#),
            201,
            owned(&[("content-range", "*/*"), applied("return=representation"), JSON, profile, vary]),
            None,
        ),
        (
            "insert counted",
            false,
            ask("POST", "/items", &[json[0], ("prefer", "count=exact")], r#"{"note":"w5"}"#),
            201,
            owned(&[("content-range", "*/1"), applied("count=exact"), vary]),
            None,
        ),
        (
            "two rows headers-only",
            false,
            ask("POST", "/items", &[json[0], ("prefer", "return=headers-only")], r#"[{"note":"w6"},{"note":"w7"}]"#),
            201,
            owned(&[("content-range", "*/*"), applied("return=headers-only"), vary]),
            None,
        ),
        (
            "a key of two columns",
            false,
            ask("POST", "/pairs", &[json[0], ("prefer", "return=headers-only")], r#"{"a":10,"b":20,"note":"x"}"#),
            201,
            owned(&[
                ("location", "/pairs?a=eq.10&b=eq.20"),
                ("content-range", "*/*"),
                applied("return=headers-only"),
                vary,
            ]),
            None,
        ),
        (
            "a key to encode",
            false,
            ask("POST", "/tags", &[json[0], ("prefer", "return=headers-only")], r#"{"name":"a b/c&d?é","n":1}"#),
            201,
            owned(&[
                ("location", "/tags?name=eq.a%20b%2Fc%26d%3F%C3%A9"),
                ("content-range", "*/*"),
                applied("return=headers-only"),
                vary,
            ]),
            None,
        ),
        (
            "no key",
            false,
            ask("POST", "/nokey", &[json[0], ("prefer", "return=headers-only")], r#"{"a":1,"b":"x"}"#),
            201,
            owned(&[("content-range", "*/*"), applied("return=headers-only"), vary]),
            None,
        ),
        (
            "a table with a space",
            false,
            ask("POST", "/odd%20name", &[json[0], ("prefer", "return=headers-only")], r#"{"id":5}"#),
            201,
            owned(&[("location", "/odd name?id=eq.5"), ("content-range", "*/*"), applied("return=headers-only"), vary]),
            None,
        ),
        (
            "missing=null",
            false,
            ask("POST", "/items", &[json[0], ("prefer", "missing=null, handling=strict")], r#"{"note":"w8"}"#),
            201,
            owned(&[("content-range", "*/*"), applied("missing=null, handling=strict"), vary]),
            None,
        ),
        (
            "an upsert headers-only",
            false,
            ask(
                "POST",
                "/tags?on_conflict=name",
                &[json[0], ("prefer", "return=headers-only, resolution=merge-duplicates")],
                r#"{"name":"t1","n":5}"#,
            ),
            200,
            owned(&[
                ("location", "/tags?name=eq.t1"),
                ("content-range", "*/*"),
                applied("resolution=merge-duplicates, return=headers-only"),
                vary,
            ]),
            None,
        ),
        (
            "update",
            false,
            ask("PATCH", "/items?note=eq.a1", &json, r#"{"n":2}"#),
            204,
            owned(&[("content-range", "0-0/*"), vary]),
            None,
        ),
        (
            "update counted",
            false,
            ask("PATCH", "/items?note=eq.a1", &[json[0], ("prefer", "count=exact")], r#"{"n":3}"#),
            204,
            owned(&[("content-range", "0-0/1"), applied("count=exact"), vary]),
            None,
        ),
        (
            "update of nothing",
            false,
            ask("PATCH", "/items?note=eq.nobody", &json, r#"{"n":9}"#),
            204,
            owned(&[("content-range", "*/*"), vary]),
            None,
        ),
        (
            "max-affected without strict",
            false,
            ask("PATCH", "/tags?n=lte.2", &[json[0], ("prefer", "max-affected=1")], r#"{"n":2}"#),
            204,
            owned(&[("content-range", "0-1/*"), vary]),
            None,
        ),
        (
            "max-affected",
            false,
            ask("PATCH", "/tags?n=lte.2", &[json[0], ("prefer", "max-affected=1, handling=strict")], r#"{"n":2}"#),
            400,
            error("PGRST124"),
            Some(
                serde_json::json!({ "code": "PGRST124", "details": "The query affects 2 rows", "hint": null, "message": "Query result exceeds max-affected preference constraint" }),
            ),
        ),
        (
            "put of a new row",
            false,
            ask("PUT", "/items?id=eq.900", &json, r#"{"id":900,"note":"p1"}"#),
            204,
            owned(&[vary]),
            None,
        ),
        (
            "put representation",
            false,
            ask(
                "PUT",
                "/items?id=eq.900",
                &[json[0], ("prefer", "return=representation")],
                r#"{"id":900,"note":"p2"}"#,
            ),
            200,
            owned(&[JSON, profile, applied("return=representation"), vary]),
            None,
        ),
        (
            "put counted",
            false,
            ask("PUT", "/items?id=eq.901", &[json[0], ("prefer", "count=exact")], r#"{"id":901,"note":"p4"}"#),
            204,
            owned(&[applied("count=exact"), vary]),
            None,
        ),
        (
            "delete",
            false,
            ask("DELETE", "/items?note=eq.a2", &[], ""),
            204,
            owned(&[("content-range", "*/*"), vary]),
            None,
        ),
        (
            "delete representation",
            false,
            ask("DELETE", "/items?note=eq.a3", &[("prefer", "return=representation")], ""),
            200,
            owned(&[("content-range", "*/*"), applied("return=representation"), JSON, profile, vary]),
            None,
        ),
        (
            "delete counted",
            false,
            ask("DELETE", "/items?note=eq.w1", &[("prefer", "count=exact")], ""),
            204,
            owned(&[("content-range", "*/1"), applied("count=exact"), vary]),
            None,
        ),
        // Functions.
        (
            "call",
            false,
            ask("POST", "/rpc/add", &json, r#"{"a":1,"b":2}"#),
            200,
            owned(&[("content-range", "0-0/*"), JSON, profile, vary]),
            Some(serde_json::json!(3)),
        ),
        (
            "call by GET counted",
            false,
            ask("GET", "/rpc/add?a=1&b=2", &[("prefer", "count=exact")], ""),
            200,
            owned(&[("content-range", "0-0/1"), applied("count=exact"), JSON, profile, vary]),
            None,
        ),
        (
            "void",
            false,
            ask("POST", "/rpc/nothing", &json, "{}"),
            204,
            owned(&[("content-range", "0-0/*"), vary]),
            None,
        ),
        (
            "void counted",
            false,
            ask("POST", "/rpc/nothing", &[json[0], ("prefer", "count=exact")], "{}"),
            204,
            owned(&[("content-range", "0-0/1"), applied("count=exact"), vary]),
            None,
        ),
        (
            "a call past max-affected",
            false,
            ask("GET", "/rpc/stable_set", &[("prefer", "handling=strict, max-affected=1")], ""),
            400,
            error("PGRST124"),
            Some(
                serde_json::json!({ "code": "PGRST124", "details": "The query affects 4 rows", "hint": null, "message": "Query result exceeds max-affected preference constraint" }),
            ),
        ),
        (
            "a call within max-affected",
            false,
            ask("GET", "/rpc/stable_set", &[("prefer", "handling=strict, max-affected=9")], ""),
            200,
            owned(&[("content-range", "0-3/*"), applied("handling=strict, max-affected=9"), JSON, profile, vary]),
            None,
        ),
        (
            "params=single-object",
            false,
            ask("POST", "/rpc/echo_one", &[json[0], ("prefer", "params=single-object")], r#"{"x":1}"#),
            200,
            owned(&[("content-range", "0-0/*"), JSON, profile, vary]),
            Some(serde_json::json!({ "x": 1 })),
        ),
        (
            "a call past the rows",
            false,
            ask("GET", "/rpc/stable_set?offset=10", &[("prefer", "count=exact")], ""),
            416,
            owned(&[("content-range", "*/4"), applied("count=exact"), JSON, profile, vary]),
            past(10, 4),
        ),
        // OPTIONS.
        (
            "options of a table",
            false,
            ask("OPTIONS", "/items", &[], ""),
            200,
            options("OPTIONS,GET,HEAD,POST,PUT,PATCH,DELETE"),
            None,
        ),
        (
            "options of a table without key",
            false,
            ask("OPTIONS", "/nokey", &[], ""),
            200,
            options("OPTIONS,GET,HEAD,POST,PATCH,DELETE"),
            None,
        ),
        (
            "options of a view which can not be written",
            false,
            ask("OPTIONS", "/items_sum", &[], ""),
            200,
            options("OPTIONS,GET,HEAD"),
            None,
        ),
        (
            "options of a volatile function",
            false,
            ask("OPTIONS", "/rpc/nothing", &[], ""),
            200,
            options("OPTIONS,POST"),
            None,
        ),
        (
            "options of a stable function",
            false,
            ask("OPTIONS", "/rpc/stable_set", &[], ""),
            200,
            options("OPTIONS,GET,HEAD,POST"),
            None,
        ),
        ("options of the root", false, ask("OPTIONS", "/", &[], ""), 200, options("OPTIONS,GET,HEAD"), None),
        ("options of a bad path", false, ask("OPTIONS", "/a/b", &[], ""), 404, error("PGRST125"), None),
        ("options of no table", false, ask("OPTIONS", "/nope", &[], ""), 404, error("PGRST205"), None),
        (
            "options of no function",
            false,
            ask("OPTIONS", "/rpc/nope", &[], ""),
            404,
            error("PGRST202"),
            Some(
                serde_json::json!({ "code": "PGRST202", "details": format!("Searched for the function {s}.nope without parameters, but no matches were found in the schema cache."), "hint": null, "message": format!("Could not find the function {s}.nope without parameters in the schema cache") }),
            ),
        ),
        (
            "options with no such schema",
            false,
            ask("OPTIONS", "/items", &[("accept-profile", "nope")], ""),
            406,
            error("PGRST106"),
            no_schema("nope"),
        ),
        ("options with a bad filter", false, ask("OPTIONS", "/items?id=nope.1", &[], ""), 400, error("PGRST100"), None),
        // Preferences.
        (
            "params under strict",
            false,
            ask("GET", "/items?limit=1", &[("prefer", "handling=strict, params=single-object")], ""),
            400,
            error("PGRST122"),
            Some(
                serde_json::json!({ "code": "PGRST122", "details": "Invalid preferences: params=single-object", "hint": null, "message": "Invalid preferences given with handling=strict" }),
            ),
        ),
        (
            "a preference with spaces",
            false,
            ask("GET", "/items?limit=1", &[("prefer", "count = exact")], ""),
            200,
            owned(&[("content-range", "0-0/*"), ("content-location", "/items?limit=1"), JSON, profile, vary]),
            None,
        ),
        (
            "an empty time zone",
            false,
            ask("GET", "/items?limit=1", &[("prefer", "timezone=")], ""),
            400,
            error("22023"),
            Some(
                serde_json::json!({ "code": "22023", "details": null, "hint": null, "message": "invalid value for parameter \"TimeZone\": \"\"" }),
            ),
        ),
        // One schema : no `Content-Profile` unless the request names one.
        (
            "one schema",
            true,
            ask("GET", "/items?id=eq.1", &[], ""),
            200,
            owned(&[("content-range", "0-0/*"), ("content-location", "/items?id=eq.1"), JSON, vary]),
            None,
        ),
        (
            "one schema, named",
            true,
            ask("GET", "/items?id=eq.1", &[("accept-profile", s)], ""),
            200,
            owned(&[("content-range", "0-0/*"), ("content-location", "/items?id=eq.1"), JSON, profile, vary]),
            None,
        ),
        (
            "one schema, a call",
            true,
            ask("POST", "/rpc/add", &json, r#"{"a":1,"b":2}"#),
            200,
            owned(&[("content-range", "0-0/*"), JSON, vary]),
            None,
        ),
    ];
    let mut wrong = Vec::new();
    for (name, single, asked, status, headers, body) in cases {
        let reply = handle(if single { &alone } else { &context }, &asked, now).await;
        let said = String::from_utf8_lossy(&reply.body).into_owned();
        let answered_body = serde_json::from_str::<Value>(&said).ok();
        let body_differs = body.as_ref().is_some_and(|body| answered_body.as_ref() != Some(body));
        let head_has_no_body = asked.method != "HEAD" || reply.body.is_empty();
        if reply.status != status || reply.headers != headers || body_differs || !head_has_no_body {
            wrong.push(format!(
                "{name} : {} {:?} {said}\n  wanted {status} {headers:?} {}",
                reply.status,
                reply.headers,
                body.map(|body| body.to_string()).unwrap_or_default()
            ));
        }
    }
    // What the database held was read, then the database is not reached : `PGRST000`, as PostgREST says it.
    let (_down, unreached) = made(&both, NOBODY);
    *unreached.cache.write() = context.schema_cache();
    let reply = handle(&unreached, &ask("GET", "/items?id=eq.1", &[], ""), now).await;
    let body: Value = serde_json::from_slice(&reply.body).unwrap();
    assert_eq!(
        (reply.status, &body["code"], &body["message"]),
        (503, &Value::from("PGRST000"), &Value::from("Database connection error.")),
        "{body}"
    );
    assert!(body["details"].is_string(), "what the connection said : {body}");
    assert_eq!(reply.headers, owned(&[("retry-after", "1"), JSON, ("proxy-status", "PostgREST; error=PGRST000")]));
    context.sql(&format!("DROP SCHEMA {schema} CASCADE"), &[]).await.expect("it goes");
    assert!(wrong.is_empty(), "{} answers differ :\n{}", wrong.len(), wrong.join("\n"));
}

/// Views as PostgREST 16.7 takes them (17 Dec 2026, the same objects in `public`, `hidden` and `hidden2`) : the primary
/// key it infers for each (its OpenAPI document, `<pk/>`, and the order `Location` gives), what it allows on each, the
/// rows a view of a table writes and puts, and its relationships through views, views of views, views of tables of
/// schemas which are not exposed, and views as junctions.
#[tokio::test]
async fn views_are_taken_as_postgrest_takes_them() {
    let Some(url) = crate::supabase::test_services::supabase_database() else { return };
    let schema = format!("views_{}", std::process::id());
    let (hidden, hidden2) = (format!("{schema}_hidden"), format!("{schema}_hidden2"));
    let app = tempfile::tempdir().unwrap();
    let folder = app.path().join("api_maker");
    std::fs::create_dir_all(&folder).unwrap();
    let config =
        format!("[project]\nname = \"views\"\n\n[api]\nport = 1\nschemas = [\"{schema}\"]\n\n[db]\nurl = \"{url}\"\n");
    std::fs::write(folder.join("config.toml"), config).unwrap();
    let context = Context::of_folder(&folder, &|_| None).unwrap();
    let (s, h, h2) = (schema.as_str(), hidden.as_str(), hidden2.as_str());
    let statements = [
        format!(
            "DROP SCHEMA IF EXISTS {s} CASCADE; DROP SCHEMA IF EXISTS {h} CASCADE; DROP SCHEMA IF EXISTS {h2} CASCADE;"
        ),
        format!("CREATE SCHEMA {s}; CREATE SCHEMA {h}; CREATE SCHEMA {h2};"),
        format!("GRANT USAGE ON SCHEMA {s}, {h}, {h2} TO anon, authenticated, service_role;"),
        format!("CREATE TABLE {s}.items (id serial PRIMARY KEY, note text UNIQUE, n int);"),
        format!("CREATE TABLE {s}.pairs (a int, b int, note text, PRIMARY KEY (a, b));"),
        format!("CREATE TABLE {s}.nokey (a int, b text);"),
        format!("CREATE TABLE {s}.t3 (p int, q int, r int, note text, PRIMARY KEY (p, q, r));"),
        format!("CREATE TABLE {h}.things (id int PRIMARY KEY, n int);"),
        format!("CREATE TABLE {s}.xs (id int PRIMARY KEY, name text);"),
        format!("CREATE TABLE {s}.ys (id int PRIMARY KEY, name text);"),
        format!(
            "CREATE TABLE {s}.xy (x_id int REFERENCES {s}.xs(id), y_id int REFERENCES {s}.ys(id), PRIMARY KEY (x_id, y_id));"
        ),
        format!("CREATE TABLE {h}.notes (id int PRIMARY KEY, y_id int REFERENCES {s}.ys(id), body text);"),
        format!("CREATE VIEW {s}.v_simple AS SELECT id, note FROM {s}.items;"),
        format!("CREATE VIEW {s}.v_renamed AS SELECT id AS item_id, note FROM {s}.items;"),
        format!("CREATE VIEW {s}.v_nopk AS SELECT note, n FROM {s}.items;"),
        format!("CREATE VIEW {s}.v_pair_part AS SELECT a, note FROM {s}.pairs;"),
        format!("CREATE VIEW {s}.v_pair_full AS SELECT b, a, note FROM {s}.pairs;"),
        format!("CREATE VIEW {s}.v_join AS SELECT i.id, p.a, p.b, p.note FROM {s}.items i CROSS JOIN {s}.pairs p;"),
        format!("CREATE VIEW {s}.v_on_view AS SELECT * FROM {s}.v_renamed;"),
        format!("CREATE VIEW {s}.v_hidden AS SELECT * FROM {h}.things;"),
        format!("CREATE VIEW {s}.v_computed AS SELECT id + 0 AS id, note FROM {s}.items;"),
        format!("CREATE VIEW {s}.v_twice AS SELECT id AS first_id, id AS second_id, note FROM {s}.items;"),
        format!("CREATE MATERIALIZED VIEW {s}.mv_items AS SELECT id, note FROM {s}.items;"),
        format!("CREATE VIEW {s}.v_where AS SELECT id, note FROM {s}.items WHERE n > 0 ORDER BY id;"),
        format!("CREATE VIEW {s}.v_group AS SELECT id, count(*) AS c FROM {s}.items GROUP BY id;"),
        format!("CREATE VIEW {s}.v_union AS SELECT id FROM {s}.items UNION ALL SELECT id FROM {s}.items;"),
        format!("CREATE VIEW {s}.v_nokey AS SELECT a, b FROM {s}.nokey;"),
        format!("CREATE VIEW {h2}.h_items AS SELECT id AS hid, note FROM {s}.items;"),
        format!("CREATE VIEW {s}.v_on_hidden_view AS SELECT * FROM {h2}.h_items;"),
        format!("CREATE VIEW {s}.v_subquery AS SELECT x.id, x.note FROM (SELECT id, note FROM {s}.items) x;"),
        format!("CREATE VIEW {s}.v_cte AS WITH c AS (SELECT id, note FROM {s}.items) SELECT id, note FROM c;"),
        format!("CREATE VIEW {s}.v_t3 AS SELECT q, note, r, p FROM {s}.t3;"),
        format!("CREATE VIEW {s}.v_xy AS SELECT x_id, y_id FROM {s}.xy;"),
        format!("CREATE VIEW {s}.xy_view2 AS SELECT * FROM {s}.v_xy;"),
        format!("CREATE VIEW {s}.ys_view AS SELECT id, name FROM {s}.ys;"),
        format!("CREATE VIEW {s}.ys_view2 AS SELECT id AS yid, name FROM {s}.ys_view;"),
        format!("CREATE VIEW {s}.v_hidden_notes AS SELECT id, y_id, body FROM {h}.notes;"),
        format!("INSERT INTO {s}.items (note, n) VALUES ('a1', 1), ('a2', 2);"),
        format!("INSERT INTO {s}.pairs VALUES (1, 1, 'p11');"),
        format!("INSERT INTO {h}.things VALUES (1, 10);"),
        format!(
            "INSERT INTO {s}.xs VALUES (1, 'x1'); INSERT INTO {s}.ys VALUES (1, 'y1'); INSERT INTO {s}.xy VALUES (1, 1);"
        ),
        format!("INSERT INTO {h}.notes VALUES (1, 1, 'n1');"),
        format!("GRANT ALL ON ALL TABLES IN SCHEMA {s}, {h}, {h2} TO anon, authenticated, service_role;"),
        format!("GRANT USAGE, SELECT ON ALL SEQUENCES IN SCHEMA {s} TO anon, authenticated, service_role;"),
    ];
    context.sql_script(&statements.join("\n")).await.expect("the schemas");
    let cache = context.reload_schema_cache().await.expect("read");
    let mut wrong = Vec::new();
    // The primary key of each view : the columns PostgREST marks `<pk/>`, in the order `Location` says them.
    for (view, key) in [
        ("v_simple", &["id"][..]),
        ("v_renamed", &["item_id"]),
        ("v_nopk", &[]),
        ("v_pair_part", &[]),
        ("v_pair_full", &["b", "a"]),
        ("v_join", &["id", "a", "b"]),
        ("v_on_view", &["item_id"]),
        ("v_hidden", &["id"]),
        ("v_computed", &[]),
        ("v_twice", &["first_id"]),
        ("mv_items", &["id"]),
        ("v_where", &["id"]),
        ("v_group", &["id"]),
        ("v_union", &[]),
        ("v_nokey", &[]),
        ("v_on_hidden_view", &[]),
        ("v_subquery", &["id"]),
        ("v_cte", &["id"]),
        ("v_t3", &["q", "r", "p"]),
        ("v_xy", &["x_id", "y_id"]),
        ("xy_view2", &["x_id", "y_id"]),
        ("ys_view", &["id"]),
        ("ys_view2", &["yid"]),
        ("v_hidden_notes", &["id"]),
    ] {
        let found = cache.table(s, view).map(|table| table.primary_key.clone());
        if found.as_deref() != Some(key.iter().map(|column| (*column).to_owned()).collect::<Vec<_>>().as_slice()) {
            wrong.push(format!("the key of {view} : {found:?}, PostgREST {key:?}"));
        }
    }
    let now = chrono::Utc::now().timestamp();
    let key = context.keys.publishable[0].clone();
    let ask = |method: &str, target: &str, more: &[(&str, &str)], body: &str| {
        request(method, &format!("/rest/v1{target}"), &key, None, more, body)
    };
    // What PostgREST allows on each view.
    const ALL: &str = "OPTIONS,GET,HEAD,POST,PUT,PATCH,DELETE";
    const NO_PUT: &str = "OPTIONS,GET,HEAD,POST,PATCH,DELETE";
    const READ: &str = "OPTIONS,GET,HEAD";
    for (view, allow) in [
        ("v_simple", ALL),
        ("v_renamed", ALL),
        ("v_nopk", NO_PUT),
        ("v_pair_part", NO_PUT),
        ("v_pair_full", ALL),
        ("v_join", READ),
        ("v_on_view", ALL),
        ("v_hidden", ALL),
        ("v_computed", NO_PUT),
        ("v_twice", ALL),
        ("mv_items", READ),
        ("v_where", ALL),
        ("v_group", READ),
        ("v_union", READ),
        ("v_nokey", NO_PUT),
        ("v_on_hidden_view", NO_PUT),
        ("v_subquery", READ),
        ("v_cte", READ),
        ("v_t3", ALL),
        ("v_xy", ALL),
        ("xy_view2", ALL),
        ("ys_view", ALL),
        ("ys_view2", ALL),
        ("v_hidden_notes", ALL),
    ] {
        let reply = handle(&context, &ask("OPTIONS", &format!("/{view}"), &[], ""), now).await;
        if (reply.status, header(&reply, "allow")) != (200, Some(allow)) {
            wrong.push(format!("OPTIONS {view} : {} {:?}, PostgREST {allow}", reply.status, header(&reply, "allow")));
        }
    }
    // Writes through views : where the row is, a PUT by the key, an upsert.
    let json = ("content-type", "application/json");
    let only_headers = ("prefer", "return=headers-only");
    let represented = ("prefer", "return=representation");
    for (name, asked, status, location) in [
        (
            "located by the order of the view",
            ask("POST", "/v_pair_full", &[json, only_headers], r#"{"a":2,"b":3,"note":"x"}"#),
            201,
            Some("/v_pair_full?b=eq.3&a=eq.2"),
        ),
        (
            "located by a renamed column",
            ask("POST", "/v_renamed", &[json, only_headers], r#"{"note":"r1"}"#),
            201,
            Some("/v_renamed?item_id=eq.3"),
        ),
        (
            "located in a hidden table",
            ask("POST", "/v_hidden", &[json, only_headers], r#"{"id":2,"n":20}"#),
            201,
            Some("/v_hidden?id=eq.2"),
        ),
        (
            "located by three columns",
            ask("POST", "/v_t3", &[json, only_headers], r#"{"p":1,"q":2,"r":3,"note":"x"}"#),
            201,
            Some("/v_t3?q=eq.2&r=eq.3&p=eq.1"),
        ),
        ("put", ask("PUT", "/v_simple?id=eq.1", &[json, represented], r#"{"id":1,"note":"z"}"#), 200, None),
        (
            "put of a new row",
            ask("PUT", "/v_renamed?item_id=eq.900", &[json, represented], r#"{"item_id":900,"note":"new"}"#),
            201,
            None,
        ),
        (
            "put without a key",
            ask("PUT", "/v_pair_part?a=eq.1", &[json, represented], r#"{"a":1,"note":"q"}"#),
            405,
            None,
        ),
        (
            "put in a hidden table",
            ask("PUT", "/v_hidden?id=eq.1", &[json, represented], r#"{"id":1,"n":11}"#),
            200,
            None,
        ),
        (
            "upsert",
            ask(
                "POST",
                "/v_simple",
                &[json, ("prefer", "resolution=merge-duplicates, return=representation")],
                r#"{"id":1,"note":"merged"}"#,
            ),
            200,
            None,
        ),
    ] {
        let reply = handle(&context, &asked, now).await;
        if reply.status != status || header(&reply, "location") != location {
            wrong.push(format!(
                "{name} : {} {:?} {}, PostgREST {status} {location:?}",
                reply.status,
                header(&reply, "location"),
                String::from_utf8_lossy(&reply.body)
            ));
        }
    }
    // Relationships through views.
    let several = serde_json::json!({
        "code": "PGRST201",
        "details": [
            { "cardinality": "many-to-many", "embedding": "xs with ys", "relationship": "v_xy using xy_x_id_fkey(x_id) and xy_y_id_fkey(y_id)" },
            { "cardinality": "many-to-many", "embedding": "xs with ys", "relationship": "xy using xy_x_id_fkey(x_id) and xy_y_id_fkey(y_id)" },
            { "cardinality": "many-to-many", "embedding": "xs with ys", "relationship": "xy_view2 using xy_x_id_fkey(x_id) and xy_y_id_fkey(y_id)" }
        ],
        "hint": "Try changing 'ys' to one of the following: 'ys!v_xy', 'ys!xy', 'ys!xy_view2'. Find the desired relationship in the 'details' key.",
        "message": "Could not embed because more than one relationship was found for 'xs' and 'ys'"
    });
    for (target, status, answer) in [
        ("/xy?select=x_id,ys_view2(name)", 200, serde_json::json!([{ "x_id": 1, "ys_view2": { "name": "y1" } }])),
        ("/ys_view2?select=yid,xy(x_id)", 200, serde_json::json!([{ "yid": 1, "xy": [{ "x_id": 1 }] }])),
        ("/xy_view2?select=x_id,ys(name)", 200, serde_json::json!([{ "x_id": 1, "ys": { "name": "y1" } }])),
        ("/v_xy?select=x_id,ys_view(name)", 200, serde_json::json!([{ "x_id": 1, "ys_view": { "name": "y1" } }])),
        ("/ys_view?select=id,v_xy(x_id)", 200, serde_json::json!([{ "id": 1, "v_xy": [{ "x_id": 1 }] }])),
        ("/v_hidden_notes?select=id,ys(name)", 200, serde_json::json!([{ "id": 1, "ys": { "name": "y1" } }])),
        (
            "/ys?select=id,v_hidden_notes(body)",
            200,
            serde_json::json!([{ "id": 1, "v_hidden_notes": [{ "body": "n1" }] }]),
        ),
        ("/v_hidden_notes?select=id,ys_view(name)", 200, serde_json::json!([{ "id": 1, "ys_view": { "name": "y1" } }])),
        ("/xs?select=name,ys!xy_view2(name)", 200, serde_json::json!([{ "name": "x1", "ys": [{ "name": "y1" }] }])),
        ("/xs?select=name,ys!v_xy(name)", 200, serde_json::json!([{ "name": "x1", "ys": [{ "name": "y1" }] }])),
        ("/xs?select=name,ys(name)", 300, several),
    ] {
        let reply = handle(&context, &ask("GET", target, &[], ""), now).await;
        let body: Value = serde_json::from_slice(&reply.body).unwrap_or(Value::Null);
        if (reply.status, &body) != (status, &answer) {
            wrong.push(format!("GET {target} : {} {body}\n  PostgREST {status} {answer}", reply.status));
        }
    }
    context.sql(&format!("DROP SCHEMA {s} CASCADE; "), &[]).await.expect("it goes");
    context.sql(&format!("DROP SCHEMA {h} CASCADE"), &[]).await.expect("it goes");
    context.sql(&format!("DROP SCHEMA {h2} CASCADE"), &[]).await.expect("it goes");
    assert!(wrong.is_empty(), "{} answers differ :\n{}", wrong.len(), wrong.join("\n"));
}

/// The root as PostgREST 16.7 answered it (27 Dec 2026) on the schema of `testdata/postgrest/described.sql` : the document a
/// visitor gets and the one of the server, other schemas and media types, a write. (The order of its keys aside, which
/// PostgREST has none of.)
#[tokio::test]
async fn the_root_describes_the_tables_and_functions_the_caller_may_use() {
    #[derive(Deserialize)]
    struct Answered {
        name: String,
        method: String,
        headers: BTreeMap<String, String>,
        role: String,
        status: u16,
        answered: Vec<(String, String)>,
        body: Value,
    }
    let Some(url) = crate::supabase::test_services::supabase_database() else { return };
    let app = tempfile::tempdir().unwrap();
    let folder = app.path().join("api_maker");
    std::fs::create_dir_all(&folder).unwrap();
    let config = format!(
        "[project]\nname = \"described\"\n\n[api]\nport = 55778\nschemas = [\"described\", \"described_plain\", \"public\"]\n\n[db]\nurl = \"{url}\"\n"
    );
    std::fs::write(folder.join("config.toml"), config).unwrap();
    let context = Context::of_folder(&folder, &|_| None).unwrap();
    context.sql_script(include_str!("testdata/postgrest/described.sql")).await.expect("the schema");
    context.reload_schema_cache().await.expect("the schema cache");
    let now = chrono::Utc::now().timestamp();
    let ask = |method: &str, headers: &BTreeMap<String, String>, role: &str| {
        let key = if role == "anon" { &context.keys.publishable[0] } else { &context.keys.secret[0] };
        let mut headers: Vec<(String, String)> =
            headers.iter().map(|(name, value)| (name.clone(), value.clone())).collect();
        headers.push(("apikey".to_owned(), key.clone()));
        Asked {
            method: method.to_owned(),
            path: "/rest/v1/".to_owned(),
            query: String::new(),
            headers,
            body: Bytes::new(),
            remote: std::net::IpAddr::from([127, 0, 0, 1]),
        }
    };
    let mut wrong = Vec::new();
    for line in include_str!("testdata/postgrest/openapi.jsonl").lines() {
        let one: Answered = serde_json::from_str(line).expect("a recorded answer");
        let reply = handle(&context, &ask(&one.method, &one.headers, &one.role), now).await;
        let body = if reply.body.is_empty() { Value::Null } else { serde_json::from_slice(&reply.body).unwrap() };
        if reply.status != one.status || body != one.body {
            wrong.push(format!("{} : {} instead of {}", one.name, reply.status, one.status));
        }
        for (name, value) in &one.answered {
            if !reply.headers.iter().any(|(found, said)| found == name && said == value) {
                wrong.push(format!("{} : no header {name}: {value} in {:?}", one.name, reply.headers));
            }
        }
    }
    assert!(wrong.is_empty(), "{} differ :\n{}", wrong.len(), wrong.join("\n"));

    // What the database says of it : everything to everybody, a function of the project instead, nothing.
    let known = context.schema_cache();
    let set = |name: &str, value: &str| {
        let mut cache = known.as_ref().clone();
        cache.settings.push(am_supabase::rest::schema::RoleSetting {
            role: am_supabase::rest::schema::AUTHENTICATOR.to_owned(),
            name: name.to_owned(),
            value: value.to_owned(),
            user: false,
        });
        *context.cache.write() = Arc::new(cache);
    };
    let nobody = BTreeMap::new();
    let tables = |reply: &Reply| {
        let body: Value = serde_json::from_slice(&reply.body).unwrap();
        body["definitions"].as_object().map_or(0, serde_json::Map::len)
    };
    let few = tables(&handle(&context, &ask("GET", &nobody, "anon"), now).await);
    set("pgrst.openapi_mode", "ignore-privileges");
    assert!(tables(&handle(&context, &ask("GET", &nobody, "anon"), now).await) > few);
    set("pgrst.openapi_server_proxy_uri", "https://api.example.com");
    let body: Value = serde_json::from_slice(&handle(&context, &ask("GET", &nobody, "anon"), now).await.body).unwrap();
    assert_eq!((&body["host"], &body["schemes"][0]), (&Value::from("api.example.com:443"), &Value::from("https")));
    set("pgrst.db_root_spec", "described.no_arguments");
    let reply = handle(&context, &ask("GET", &nobody, "anon"), now).await;
    assert_eq!((reply.status, String::from_utf8_lossy(&reply.body).as_ref()), (200, "1"));
    set("pgrst.openapi_mode", "disabled");
    let reply = handle(&context, &ask("GET", &nobody, "service_role"), now).await;
    let body: Value = serde_json::from_slice(&reply.body).unwrap();
    assert_eq!((reply.status, &body["code"]), (404, &Value::from("PGRST126")), "{body}");
    context.sql("DROP SCHEMA described CASCADE", &[]).await.expect("it goes");
    context.sql("DROP SCHEMA described_plain CASCADE", &[]).await.expect("it goes");
}

/// What PostgREST 16.7 refuses (`PGRST200`, a statement PostgreSQL can not read) and is joined here : a table of another
/// exposed schema, a foreign key of a table to itself by its name, a function of another schema, the rows of a function
/// by whether what they embed is there.
const JOINED_HERE: &[&str] = &[
    "by the column",
    "by the foreign key",
    "a table which only the other schema has",
    "a table of the other schema back",
    "a table of the other schema by its column",
    "the tables of the other schema",
    "the table itself by its foreign key",
    "a junction of the other schema",
    "the rows of the junction of the other schema",
    "a function of the other schema",
    "a page of a function, by what is embedded",
];

/// The answers PostgREST gave to requests of the tables and functions of a schema (`tables`, made first and gone at the end), one
/// JSON a line, against the ones of the engine : what differs, by status, range and body.
async fn differ(url: &str, schema: &str, tables: &str, recorded: &str) -> Vec<String> {
    #[derive(Deserialize)]
    struct Answered {
        method: String,
        path: String,
        headers: BTreeMap<String, String>,
        body: Option<String>,
        status: u16,
        range: Option<String>,
        answer: String,
    }
    let (_app, context) = project(url, "");
    context.expose(schema);
    context.sql_script(tables).await.expect("the tables");
    context.reload_schema_cache().await.expect("the schema cache");
    let now = chrono::Utc::now().timestamp();
    let key = context.keys.publishable[0].clone();
    let mut wrong = Vec::new();
    for line in recorded.lines() {
        let one: Answered = serde_json::from_str(line).expect("a recorded answer");
        let mut headers: Vec<(&str, &str)> =
            one.headers.iter().map(|(name, value)| (name.as_str(), value.as_str())).collect();
        let reads = matches!(one.method.as_str(), "GET" | "HEAD");
        headers.push((if reads { "accept-profile" } else { "content-profile" }, schema));
        let target = format!("/rest/v1{}", one.path);
        let asked = request(&one.method, &target, &key, None, &headers, one.body.as_deref().unwrap_or_default());
        let reply = handle(&context, &asked, now).await;
        let got = String::from_utf8_lossy(&reply.body).into_owned();
        let range = reply.headers.iter().find(|(name, _)| name == "content-range").map(|(_, value)| value.clone());
        if (reply.status, &range) != (one.status, &one.range) || parsed(&got, false) != parsed(&one.answer, false) {
            wrong.push(format!(
                "{} {} {:?}\n  wanted {} {:?} {}\n  got    {} {range:?} {got}",
                one.method, one.path, one.headers, one.status, one.range, one.answer, reply.status
            ));
        }
    }
    context.sql(&format!("DROP SCHEMA {schema} CASCADE"), &[]).await.expect("the schema goes");
    wrong
}

/// The totals a request asks for (`Prefer: count=exact`, `planned`, `estimated`), of reads, writes and functions, below and
/// above the rows a page may have, and the range of a set of values : asked of PostgREST 14.18 and 16.7 (27 Dec 2026), which
/// answered the same.
#[tokio::test]
async fn totals_are_counted_or_planned_as_postgrest_says_them() {
    let Some(url) = crate::supabase::test_services::supabase_database() else { return };
    let (tables, recorded) =
        (include_str!("testdata/postgrest/counted.sql"), include_str!("testdata/postgrest/counted.jsonl"));
    let wrong = differ(&url, "counted", tables, recorded).await;
    assert!(wrong.is_empty(), "{} differ :\n{}", wrong.len(), wrong.join("\n"));
}

/// What a function is given in the address of a `GET` : a value for each argument, read by the type of the argument, several for
/// the last one of a variadic function. Asked of PostgREST 14.18 and 16.7 (27 Dec 2026), which answered the same.
#[tokio::test]
async fn a_function_takes_the_arguments_of_a_get_as_postgrest_gives_them() {
    let Some(url) = crate::supabase::test_services::supabase_database() else { return };
    let (tables, recorded) =
        (include_str!("testdata/postgrest/given.sql"), include_str!("testdata/postgrest/given.jsonl"));
    let wrong = differ(&url, "given", tables, recorded).await;
    assert!(wrong.is_empty(), "{} differ :\n{}", wrong.len(), wrong.join("\n"));
}

/// The tables a request embeds, by every name they go by : 77 requests asked of PostgREST 16.7 (27 Dec 2026) on the
/// schemas of `testdata/postgrest/related.sql`, where foreign keys leave the schema (to an exposed one and to one which
/// is not), come twice, lead to the table itself or are seen through views.
#[tokio::test]
async fn embedded_tables_are_found_as_postgrest_finds_them() {
    #[derive(Deserialize)]
    struct Answered {
        name: String,
        path: String,
        headers: BTreeMap<String, String>,
        status: u16,
        answer: String,
    }
    let Some(url) = crate::supabase::test_services::supabase_database() else { return };
    let app = tempfile::tempdir().unwrap();
    let folder = app.path().join("api_maker");
    std::fs::create_dir_all(&folder).unwrap();
    let config = format!(
        "[project]\nname = \"related\"\n\n[api]\nport = 55778\nschemas = [\"related\", \"related_other\", \"public\"]\n\n[db]\nurl = \"{url}\"\n"
    );
    std::fs::write(folder.join("config.toml"), config).unwrap();
    let context = Context::of_folder(&folder, &|_| None).unwrap();
    context.sql_script(include_str!("testdata/postgrest/related.sql")).await.expect("the schemas");
    context.reload_schema_cache().await.expect("the schema cache");
    let now = chrono::Utc::now().timestamp();
    let key = context.keys.publishable[0].clone();
    let mut wrong = Vec::new();
    for line in include_str!("testdata/postgrest/related.jsonl").lines() {
        let one: Answered = serde_json::from_str(line).expect("a recorded answer");
        let headers: Vec<(&str, &str)> =
            one.headers.iter().map(|(name, value)| (name.as_str(), value.as_str())).collect();
        let reply =
            handle(&context, &request("GET", &format!("/rest/v1{}", one.path), &key, None, &headers, ""), now).await;
        let got = String::from_utf8_lossy(&reply.body).into_owned();
        if JOINED_HERE.contains(&one.name.as_str()) {
            assert!(one.status >= 400 && reply.status == 200, "{} : {} {got}", one.name, reply.status);
            continue;
        }
        let wanted = parsed(&one.answer, false);
        if reply.status != one.status || parsed(&got, false) != wanted {
            wrong.push(format!(
                "{} : {}\n  wanted {} {}\n  got    {} {got}",
                one.name, one.path, one.status, one.answer, reply.status
            ));
        }
    }
    assert!(wrong.is_empty(), "{} differ :\n{}", wrong.len(), wrong.join("\n"));
    context.sql("DROP SCHEMA related, related_other, related_hidden CASCADE", &[]).await.expect("the schemas go");
}
