//! Who is signed in (`GET /user`), which an app asks before each of its pages : what is said of a token whose user, session or
//! ids are not there, and the one statement which finds them, kept prepared on the connections. The tests need a database with
//! Supabase's schemas (`AM_TEST_SUPABASE_DB`).

use bytes::Bytes;
use serde_json::{Value, json};

use super::*;

/// A project on the database of the tests, with one more line in `[api]`.
fn project(url: &str, api: &str) -> (tempfile::TempDir, Context) {
    let folder = tempfile::tempdir().unwrap();
    let own = folder.path().join("api_maker");
    std::fs::create_dir_all(&own).unwrap();
    let config = format!("[project]\nname = \"signed-in\"\n\n[api]\n{api}\n\n[db]\nurl = \"{url}\"\n");
    std::fs::write(own.join("config.toml"), config).unwrap();
    let context = Context::of_folder(&own, &|_| None).unwrap();
    (folder, context)
}

async fn ask(context: &Context, method: &str, address: &str, token: &str, body: &Value) -> (u16, Value) {
    let (path, query) = address.split_once('?').unwrap_or((address, ""));
    let asked = Asked {
        method: method.to_owned(),
        path: format!("/auth/v1{path}"),
        query: query.to_owned(),
        headers: vec![
            ("apikey".to_owned(), context.keys.publishable[0].clone()),
            ("authorization".to_owned(), format!("Bearer {token}")),
            ("x-supabase-api-version".to_owned(), "2024-01-01".to_owned()),
        ],
        body: if body.is_null() { Bytes::new() } else { Bytes::from(body.to_string()) },
        remote: std::net::IpAddr::from([127, 0, 0, 1]),
    };
    let reply = handle(context, &asked, chrono::Utc::now().timestamp()).await;
    (reply.status, serde_json::from_slice(&reply.body).unwrap_or(Value::Null))
}

/// Somebody who signed up : their token and their id.
async fn somebody(context: &Context) -> (String, String) {
    let who =
        json!({ "email": format!("in-{}@example.com", uuid::Uuid::new_v4().simple()), "password": "a-good-password" });
    let (status, said) = ask(context, "POST", "/signup", &context.keys.anon_key, &who).await;
    assert_eq!(status, 200, "{said}");
    let text = |value: &Value| value.as_str().expect("a text").to_owned();
    (text(&said["access_token"]), text(&said["user"]["id"]))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_token_whose_user_or_session_is_not_there_is_refused_as_auth_refuses_it() {
    let Some(url) = crate::supabase::test_services::supabase_database() else { return };
    let (_app, context) = project(&url, "");
    let ((token, ann), (_, bob)) = (somebody(&context).await, somebody(&context).await);
    let who = async |token: &str| ask(&context, "GET", "/user", token, &Value::Null).await;
    let (status, said) = who(&token).await;
    assert_eq!((status, said["id"].as_str()), (200, Some(ann.as_str())));
    assert!(said.get("_password").is_none() && said["identities"][0]["provider"] == "email", "{said}");

    let session = context
        .sql("SELECT id::text FROM auth.sessions WHERE user_id = $1::uuid", &[Some(ann.clone())])
        .await
        .expect("the session")
        .rows[0][0]
        .clone()
        .expect("an id");
    let nobody = uuid::Uuid::new_v4().to_string();
    let exp = chrono::Utc::now().timestamp() + 600;
    let nil = uuid::Uuid::nil().to_string();
    // The words are the ones of `maybeLoadUserOrSession` of Auth 2.200.
    for (sub, session, expected) in [
        (Some(ann.as_str()), None, Ok(())),
        (Some(ann.as_str()), Some(session.as_str()), Ok(())),
        (Some(ann.as_str()), Some(""), Ok(())),
        (Some(ann.as_str()), Some(nil.as_str()), Ok(())),
        (None, None, Err((403, "bad_jwt", "invalid claim: missing sub claim"))),
        (Some("ann"), None, Err((400, "bad_jwt", "invalid claim: sub claim must be a UUID"))),
        (Some(ann.as_str()), Some("mine"), Err((403, "bad_jwt", "invalid claim: session_id claim must be a UUID"))),
        (Some(nobody.as_str()), None, Err((403, "user_not_found", "User from sub claim in JWT does not exist"))),
        (
            Some(nobody.as_str()),
            Some(nobody.as_str()),
            Err((403, "user_not_found", "User from sub claim in JWT does not exist")),
        ),
        (
            Some(ann.as_str()),
            Some(nobody.as_str()),
            Err((403, "session_not_found", "Session from session_id claim in JWT does not exist")),
        ),
        // The session of somebody else is none of theirs.
        (
            Some(bob.as_str()),
            Some(session.as_str()),
            Err((403, "session_not_found", "Session from session_id claim in JWT does not exist")),
        ),
    ] {
        let mut claims = Map::new();
        claims.insert("role".to_owned(), json!("authenticated"));
        claims.insert("exp".to_owned(), json!(exp));
        claims.extend(sub.map(|sub| ("sub".to_owned(), json!(sub))));
        claims.extend(session.map(|session| ("session_id".to_owned(), json!(session))));
        let token = am_crypto::jws::sign_hs256(&claims, context.keys.jwt_secret.as_bytes());
        let (status, said) = who(&token).await;
        let got = match status {
            200 => Ok(()),
            _ => Err((status, said["code"].as_str().unwrap_or_default(), said["message"].as_str().unwrap_or_default())),
        };
        assert_eq!(got, expected, "{claims:?}");
    }
    // Somebody banned, then their session ended, then the user gone : seen by the very next request.
    let sql = async |sql: &str| context.sql(sql, &[Some(ann.clone())]).await.expect("done");
    sql("UPDATE auth.users SET banned_until = now() + interval '1 hour' WHERE id = $1::uuid").await;
    assert_eq!(who(&token).await.1["code"], "user_banned");
    sql("UPDATE auth.users SET banned_until = NULL WHERE id = $1::uuid").await;
    assert_eq!(who(&token).await.0, 200);
    sql("DELETE FROM auth.sessions WHERE user_id = $1::uuid").await;
    assert_eq!(who(&token).await.1["code"], "session_not_found");
    sql("DELETE FROM auth.users WHERE id = $1::uuid").await;
    assert_eq!(who(&token).await.1["code"], "user_not_found");
    context.sql("DELETE FROM auth.users WHERE id = $1::uuid", &[Some(bob)]).await.expect("they go");
}

/// PostgreSQL parses and plans the statement once on a connection, unless the project says not to ; one it no longer has
/// (a pooler), or whose columns changed, is asked again and answers.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_statement_which_finds_who_is_signed_in_is_kept_prepared() {
    let Some(url) = crate::supabase::test_services::supabase_database() else { return };
    for (api, kept) in [("", 1), ("prepared_statements = false", 0)] {
        let (_app, context) = project(&url, api);
        let (token, id) = somebody(&context).await;
        let who = async || ask(&context, "GET", "/user", &token, &Value::Null).await.0;
        // What the server keeps for the connection the requests ran on (the last one given back : the next taken).
        let statements = async || {
            let sql = "SELECT count(*)::text FROM pg_prepared_statements WHERE NOT from_sql \
                       AND statement LIKE 'SELECT json_build_object(%auth.sessions%'";
            context.sql(sql, &[]).await.expect("the statements kept").rows[0][0].clone().expect("a number")
        };
        for _ in 0..3 {
            assert_eq!(who().await, 200, "{api}");
        }
        assert_eq!(statements().await, kept.to_string(), "{api}");
        context.sql_script("DEALLOCATE ALL").await.expect("the server forgets them");
        assert_eq!(who().await, 200, "{api} : a statement the server does not have any more");
        assert_eq!(statements().await, kept.to_string(), "{api}");
        context.sql("DELETE FROM auth.users WHERE id = $1::uuid", &[Some(id)]).await.expect("they go");
    }
    // The columns of a statement which was kept changed.
    let (_app, context) = project(&url, "");
    let table = format!("signed_in_{}", std::process::id());
    let read = async || context.read(&format!("SELECT * FROM public.{table}"), &[]).await.expect("read").rows;
    let script = async |sql: String| context.sql_script(&sql).await.expect("done");
    script(format!("CREATE TABLE public.{table} (one text); INSERT INTO public.{table} VALUES ('1')")).await;
    assert_eq!(read().await, [[Some("1".to_owned())]]);
    script(format!("ALTER TABLE public.{table} ADD COLUMN two text DEFAULT '2'")).await;
    assert_eq!(read().await, [[Some("1".to_owned()), Some("2".to_owned())]]);
    script(format!("DROP TABLE public.{table}")).await;
    let gone = context.read(&format!("SELECT * FROM public.{table}"), &[]).await;
    assert!(matches!(&gone, Err(error) if error.code() == Some("42P01")), "{gone:?}");
}
