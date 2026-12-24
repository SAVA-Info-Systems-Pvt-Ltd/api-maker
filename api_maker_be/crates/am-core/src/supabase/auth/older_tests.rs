//! A project whose `auth` is older than the programs of the OAuth 2.1 server : its sessions have no `oauth_client_id` and no
//! `scopes`. The test needs a database with Supabase's schemas (`AM_TEST_SUPABASE_DB`), beside which it makes one of its own :
//! else it does nothing.

use bytes::Bytes;
use serde_json::{Value, json};

use super::*;

/// The project on a database, whose folder goes with it.
fn project(url: &str) -> (tempfile::TempDir, Context) {
    let folder = tempfile::tempdir().expect("a folder");
    let own = folder.path().join("api_maker");
    std::fs::create_dir_all(&own).expect("its folder");
    let config = format!("[project]\nname = \"older\"\n\n[db]\nurl = \"{url}\"\n");
    std::fs::write(own.join("config.toml"), config).expect("its settings");
    let context = Context::of_folder(&own, &|_| None).expect("the project");
    (folder, context)
}

/// What Auth answers to a request with a key of the project, and the token of a user when there is one.
async fn ask(context: &Context, method: &str, address: &str, key: &str, token: &str, body: Value) -> (u16, Value) {
    let (path, query) = address.split_once('?').unwrap_or((address, ""));
    let bearer = format!("Bearer {}", if token.is_empty() { key } else { token });
    let asked = Asked {
        method: method.to_owned(),
        path: format!("/auth/v1{path}"),
        query: query.to_owned(),
        headers: vec![("apikey".to_owned(), key.to_owned()), ("authorization".to_owned(), bearer)],
        body: if body.is_null() { Bytes::new() } else { Bytes::from(body.to_string()) },
        remote: std::net::IpAddr::from([127, 0, 0, 1]),
    };
    let reply = handle(context, &asked, chrono::Utc::now().timestamp()).await;
    (reply.status, serde_json::from_slice(&reply.body).unwrap_or(Value::Null))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn users_of_a_database_which_knows_no_programs_sign_in_and_stay_signed_in() {
    let Ok(url) = std::env::var("AM_TEST_SUPABASE_DB") else { return };
    let (_folder, newer) = project(&url);
    let name = format!("older_auth_{}", uuid::Uuid::new_v4().simple());
    // (A database is made and removed outside a transaction.)
    let alone = async |statement: String| {
        let pool = newer.pool().expect("the pool");
        let ran = crate::engine::postgres::rows(&pool, &statement, &[], false).await;
        ran.map(|_| ()).map_err(|error| format!("{statement} : {error:?}"))
    };
    alone(format!("CREATE DATABASE {name}")).await.expect("a database");
    // The tables of `auth`, by what the catalog says of the ones of today.
    let made = newer
        .sql(
            "SELECT format('CREATE TABLE auth.%I (%s)', c.relname, string_agg(format('%I %s', a.attname, \
                 CASE WHEN t.typnamespace = 'auth'::regnamespace THEN 'text' ELSE format_type(a.atttypid, a.atttypmod) END), \
                 ', ' ORDER BY a.attnum)) \
             FROM pg_attribute a JOIN pg_class c ON c.oid = a.attrelid JOIN pg_type t ON t.oid = a.atttypid \
             WHERE c.relnamespace = 'auth'::regnamespace AND c.relkind = 'r' AND a.attnum > 0 AND NOT a.attisdropped \
                 AND NOT (c.relname = 'sessions' AND a.attname IN ('oauth_client_id', 'scopes')) GROUP BY c.relname",
            &[],
        )
        .await
        .expect("the tables of today");
    let made: Vec<String> = made.rows.into_iter().filter_map(|row| row.into_iter().next().flatten()).collect();
    assert!(made.iter().any(|table| table.starts_with("CREATE TABLE auth.sessions (")), "{made:?}");
    let (server, _) = url.rsplit_once('/').expect("the database of an address");
    let (_folder, older) = project(&format!("{server}/{name}"));
    older.sql_script(&format!("CREATE SCHEMA auth;\n{};", made.join(";\n"))).await.expect("the tables");

    let (anon, service) = (older.keys.anon_key.clone(), older.keys.service_role_key.clone());
    let who = json!({ "email": "ann@example.com", "password": "a-good-password" });
    let mut new = who.clone();
    new["email_confirm"] = json!(true);
    let (status, said) = ask(&older, "POST", "/admin/users", &service, "", new).await;
    assert_eq!(status, 200, "{said}");
    let (status, mut said) = ask(&older, "POST", "/token?grant_type=password", &anon, "", who).await;
    for _ in 0..2 {
        assert_eq!(status, 200, "{said}");
        let access = said["access_token"].as_str().expect("a token").to_owned();
        let (status, user) = ask(&older, "GET", "/user", &anon, &access, Value::Null).await;
        assert_eq!((status, user["email"].as_str()), (200, Some("ann@example.com")), "{user}");
        let refresh = json!({ "refresh_token": said["refresh_token"] });
        let (status, next) = ask(&older, "POST", "/token?grant_type=refresh_token", &anon, "", refresh).await;
        assert_eq!(status, 200, "{next}");
        said = next;
    }
    // A session which went is nobody's.
    older.sql("DELETE FROM auth.sessions", &[]).await.expect("they go");
    let access = said["access_token"].as_str().expect("a token");
    let (status, refused) = ask(&older, "GET", "/user", &anon, access, Value::Null).await;
    assert_eq!((status, refused["error_code"].as_str()), (403, Some("session_not_found")), "{refused}");
    drop(older);
    alone(format!("DROP DATABASE {name} WITH (FORCE)")).await.expect("it goes");
}
