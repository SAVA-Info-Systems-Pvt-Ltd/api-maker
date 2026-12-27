//! The sessions of a user whom a program signed in for (`[auth.oauth_server]`) : the program ends its own one, no other. The
//! test needs a database with Supabase's schemas (`AM_TEST_SUPABASE_DB`) : else it does nothing.

use bytes::Bytes;
use serde_json::{Value, json};

use super::*;

/// What Auth answers to a user, or to a program with the token it has of them.
async fn ask(context: &Context, method: &str, address: &str, token: &str, body: &Value) -> (u16, Value) {
    let (path, query) = address.split_once('?').unwrap_or((address, ""));
    let asked = Asked {
        method: method.to_owned(),
        path: format!("/auth/v1{path}"),
        query: query.to_owned(),
        headers: vec![
            ("apikey".to_owned(), context.keys.publishable[0].clone()),
            ("authorization".to_owned(), format!("Bearer {token}")),
        ],
        body: if body.is_null() { Bytes::new() } else { Bytes::from(body.to_string()) },
        remote: std::net::IpAddr::from([127, 0, 0, 1]),
    };
    let reply = handle(context, &asked, chrono::Utc::now().timestamp()).await;
    (reply.status, serde_json::from_slice(&reply.body).unwrap_or(Value::Null))
}

/// The claims of a token.
fn claims_of(token: &str) -> Map<String, Value> {
    use base64::Engine as _;
    let part = token.split('.').nth(1).expect("the claims");
    serde_json::from_slice(&base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(part).expect("base64"))
        .expect("JSON")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_program_ends_its_own_session_and_no_other_one() {
    let Ok(url) = std::env::var("AM_TEST_SUPABASE_DB") else { return };
    let folder = tempfile::tempdir().unwrap();
    let own = folder.path().join("api_maker");
    std::fs::create_dir_all(&own).unwrap();
    std::fs::write(own.join("config.toml"), format!("[project]\nname = \"programs\"\n\n[db]\nurl = \"{url}\"\n"))
        .unwrap();
    let context = Context::of_folder(&own, &|_| None).unwrap();
    let email = format!("program-{}@example.com", uuid::Uuid::new_v4().simple());
    let who = json!({ "email": email, "password": "a-good-password", "email_confirm": true });
    let (status, user) = ask(&context, "POST", "/admin/users", &context.keys.service_role_key, &who).await;
    assert_eq!(status, 200, "{user}");
    let id = user["id"].as_str().expect("an id").to_owned();
    let visitor = context.keys.anon_key.clone();
    let signs_in = async || {
        let (status, said) = ask(&context, "POST", "/token?grant_type=password", &visitor, &who).await;
        assert_eq!(status, 200, "{said}");
        said["access_token"].as_str().expect("a token").to_owned()
    };
    // Three sessions : the browser's, another device's, and the one of the program, whose token names it.
    let (browser, _device, session) = (signs_in().await, signs_in().await, signs_in().await);
    let mut claims = claims_of(&session);
    claims.insert("client_id".to_owned(), json!(uuid::Uuid::new_v4().to_string()));
    let program = am_crypto::jws::sign_hs256(&claims, context.keys.jwt_secret.as_bytes());
    let sessions = async || {
        let found = context
            .sql("SELECT id::text FROM auth.sessions WHERE user_id = $1::uuid", &[Some(id.clone())])
            .await
            .expect("the sessions");
        found.rows.into_iter().filter_map(|row| row.into_iter().next().flatten()).collect::<Vec<String>>()
    };
    assert_eq!(sessions().await.len(), 3);

    // Everywhere, everywhere else : not for a program, as GoTrue 2.199.0 says it.
    for address in ["/logout", "/logout?scope=", "/logout?scope=global", "/logout?scope=others"] {
        let (status, said) = ask(&context, "POST", address, &program, &Value::Null).await;
        assert_eq!(
            (status, said["error_code"].as_str().or(said["code"].as_str())),
            (403, Some("no_authorization")),
            "{address} {said}"
        );
    }
    assert_eq!(sessions().await.len(), 3);
    // Its own : that one goes, and the others stay.
    let (status, said) = ask(&context, "POST", "/logout?scope=local", &program, &Value::Null).await;
    assert_eq!((status, &said), (204, &Value::Null));
    let left = sessions().await;
    assert_eq!(left.len(), 2);
    assert!(!left.contains(&claims["session_id"].as_str().expect("its session").to_owned()));
    // The user is signed in where they were, and ends all of them.
    assert_eq!(ask(&context, "GET", "/user", &browser, &Value::Null).await.0, 200);
    assert_eq!(ask(&context, "POST", "/logout?scope=nowhere", &browser, &Value::Null).await.0, 400);
    assert_eq!(ask(&context, "POST", "/logout", &browser, &Value::Null).await.0, 204);
    assert!(sessions().await.is_empty());
    context.sql("DELETE FROM auth.users WHERE id = $1::uuid", &[Some(id.clone())]).await.expect("the user goes");
}
