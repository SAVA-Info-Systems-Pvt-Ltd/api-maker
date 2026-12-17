//! The tokens of other services : an issuer published by a server of the test, its keys read, its tokens taken by the
//! checks of the Data API, Storage, Realtime and the functions, and refused by Auth's. With a database with Supabase's
//! roles (`AM_TEST_SUPABASE_DB`), `/rest/v1` answers such a token with the rows its user may read.

use std::sync::Arc;

use serde_json::{Value, json};

use super::*;
use crate::oidc::tests::{rsa_jwk, rsa_pair, rsa_token};
use crate::supabase::{Asked, Context, handle_whole};
use crate::testing::{MockAsked, mock_http, mock_json};

/// What a server of the test publishes : its keys, which may change.
type Published = Arc<parking_lot::Mutex<Vec<Value>>>;

/// A server of the test which publishes an issuer at `/realm` : its address, the issuer, and the requests it got.
async fn issuer(published: Published) -> (String, String, Arc<parking_lot::Mutex<Vec<MockAsked>>>) {
    let cell = Arc::new(parking_lot::Mutex::new(String::new()));
    let named = Arc::clone(&cell);
    let (base, seen) = mock_http(move |asked| match asked.path.as_str() {
        "/realm/.well-known/openid-configuration" => {
            let issuer = named.lock().clone();
            mock_json(200, &json!({ "issuer": issuer, "jwks_uri": format!("{issuer}/certs") }))
        }
        "/realm/certs" => mock_json(200, &json!({ "keys": published.lock().clone() })),
        _ => mock_json(404, &json!({})),
    })
    .await;
    let issuer = format!("{base}/realm");
    cell.lock().clone_from(&issuer);
    crate::oidc::forget(&base);
    (base, issuer, seen)
}

fn object(value: Value) -> serde_json::Map<String, Value> {
    match value {
        Value::Object(map) => map,
        _ => serde_json::Map::new(),
    }
}

fn mine(issuer: &str) -> ThirdParty {
    ThirdParty { setting: "auth.third_party.custom.mine".to_owned(), issuer: issuer.to_owned() }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_token_of_an_issuer_of_the_settings_is_taken_and_no_other() {
    let pair = rsa_pair();
    let ec = am_crypto::jws::EcKey::generate("e1").expect("a key");
    let published: Published = Arc::new(parking_lot::Mutex::new(vec![rsa_jwk(&pair, "r1"), ec.public_jwk()]));
    let (base, realm, _seen) = issuer(Arc::clone(&published)).await;
    let other = ThirdParty { setting: "auth.third_party.custom.gone".to_owned(), issuer: format!("{base}/gone") };
    let keys = Arc::new(ThirdPartyKeys::of(vec![mine(&realm), other]));
    let failed = keys.read().await;
    assert_eq!(failed.len(), 1, "{failed:?}");
    assert!(failed[0].starts_with("auth.third_party.custom.gone : "), "{failed:?}");
    assert_eq!(keys.count(), 2, "the keys of the issuer which answered");

    let now = chrono::Utc::now().timestamp();
    let claims = |iss: &str, exp: i64| json!({ "iss": iss, "sub": "user-1", "role": "authenticated", "exp": exp });
    // RS256 and ES256, the issuer with or without its last slash.
    let rs = rsa_token(&pair, "r1", &claims(&realm, now + 600));
    let taken = keys.verify(&rs, now).expect("a token of the issuer").expect("taken");
    assert_eq!((taken["sub"].as_str(), taken["role"].as_str()), (Some("user-1"), Some("authenticated")));
    let es = am_crypto::jws::sign_es256(&object(claims(&format!("{realm}/"), now + 600)), &ec).expect("signed");
    assert!(keys.verify(&es, now).expect("a token of the issuer").is_ok());
    // Expired, signed by another key with the same id, or by a secret : refused.
    let old = rsa_token(&pair, "r1", &claims(&realm, now - 1));
    assert_eq!(keys.verify(&old, now), Some(Err(Refused::Expired)));
    let forger = am_crypto::jws::EcKey::generate("e1").expect("a key");
    let forged = am_crypto::jws::sign_es256(&object(claims(&realm, now + 600)), &forger).expect("signed");
    assert_eq!(keys.verify(&forged, now), Some(Err(Refused::Signature)));
    let secret = am_crypto::jws::sign_hs256(&object(claims(&realm, now + 600)), b"anybody's secret");
    assert_eq!(keys.verify(&secret, now), Some(Err(Refused::Signature)));
    // Another issuer, or none : no token of theirs, the project's own check says what it is.
    let elsewhere = rsa_token(&pair, "r1", &claims("https://other.example.com", now + 600));
    assert_eq!(keys.verify(&elsewhere, now), None);
    assert_eq!(keys.verify(&rsa_token(&pair, "r1", &json!({ "sub": "x" })), now), None);
    assert_eq!(keys.verify("not a token", now), None);

    // A key the issuer published since : refused at first, the keys read again behind it, then taken.
    let next = am_crypto::jws::EcKey::generate("e2").expect("a key");
    published.lock().push(next.public_jwk());
    crate::oidc::forget(&base);
    let fresh = am_crypto::jws::sign_es256(&object(claims(&realm, now + 600)), &next).expect("signed");
    assert_eq!(keys.verify(&fresh, now), Some(Err(Refused::Algorithm("ES256".to_owned()))));
    for _ in 0..100 {
        if keys.count() == 3 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    assert_eq!(keys.count(), 3, "read again");
    assert!(keys.verify(&fresh, now).expect("a token of the issuer").is_ok());
    // An issuer which can not be read keeps the keys read before.
    *published.lock() = Vec::new();
    crate::oidc::forget(&base);
    let failed = keys.read().await;
    assert!(failed.iter().any(|why| why.contains("does not contain any JWK keys")), "{failed:?}");
    assert_eq!(keys.count(), 3);
}

/// A project whose settings take the tokens of an issuer.
fn project(issuer: &str, url: &str) -> (tempfile::TempDir, Arc<Context>) {
    let app = tempfile::tempdir().unwrap();
    let own = app.path().join("api_maker");
    std::fs::create_dir_all(&own).unwrap();
    std::fs::create_dir_all(app.path().join("supabase")).unwrap();
    std::fs::write(own.join("config.toml"), format!("[db]\nurl = \"{url}\"\n")).unwrap();
    std::fs::write(
        app.path().join("supabase").join("config.toml"),
        format!(
            "project_id = \"other\"\n\n[auth.third_party.custom.mine]\nenabled = true\nissuer_url = \"{issuer}\"\n"
        ),
    )
    .unwrap();
    let context = Arc::new(Context::of_folder(&own, &|_| None).unwrap());
    (app, context)
}

fn asked(path: &str, query: &str, headers: &[(&str, &str)]) -> Asked {
    Asked {
        method: "GET".to_owned(),
        path: path.to_owned(),
        query: query.to_owned(),
        headers: headers.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect(),
        body: bytes::Bytes::new(),
        remote: std::net::IpAddr::from([127, 0, 0, 1]),
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_endpoints_take_a_token_of_another_service_and_auth_does_not() {
    let pair = rsa_pair();
    let published: Published = Arc::new(parking_lot::Mutex::new(vec![rsa_jwk(&pair, "r1")]));
    let (_base, realm, _seen) = issuer(published).await;
    let (_app, context) = project(&realm, "postgresql://postgres:postgres@127.0.0.1:1/postgres");
    assert_eq!(context.keys.third_party.issuers(), [mine(&realm)]);
    assert_eq!(context.keys.third_party.read().await, Vec::<String>::new());
    let now = chrono::Utc::now().timestamp();
    let token =
        rsa_token(&pair, "r1", &json!({ "iss": realm, "sub": "user-1", "role": "authenticated", "exp": now + 600 }));
    let key = context.keys.publishable[0].clone();
    let bearer = format!("Bearer {token}");
    let caller = context.keys.caller(Some(&key), Some(&bearer), now).expect("the Data API takes it");
    assert_eq!((caller.role.as_str(), caller.user_id()), ("authenticated", Some("user-1")));
    assert_eq!(caller.user_token.as_deref(), Some(token.as_str()));
    // No role : anon, as PostgREST decides.
    let plain = rsa_token(&pair, "r1", &json!({ "iss": realm, "sub": "user-2", "exp": now + 600 }));
    let anon = context.keys.caller(Some(&key), Some(&format!("Bearer {plain}")), now).expect("taken");
    assert_eq!((anon.role.as_str(), anon.user_id()), ("anon", Some("user-2")));
    // Auth takes the project's own tokens only : as its server, it does not know this one.
    assert!(context.keys.caller_own(Some(&key), Some(&bearer), now).is_err());
    let user = handle_whole(
        &context,
        &asked("/auth/v1/user", "", &[("apikey", &key), ("authorization", &bearer)]),
        "/auth/v1/user",
        now,
    )
    .await;
    assert_eq!(user.status, 403, "{}", String::from_utf8_lossy(&user.body));
    assert!(String::from_utf8_lossy(&user.body).contains("bad_jwt"));
    // An API key is one of the project's, never a token of another service.
    assert!(context.keys.api_key(&token, now).is_none());
    // The project's own tokens are taken as before.
    let own = am_crypto::jws::sign_es256(
        &object(json!({ "sub": "u", "role": "authenticated", "exp": now + 60 })),
        &context.keys.signing,
    )
    .expect("signed");
    assert!(context.keys.verify(&own, now).is_ok() && context.keys.verify_own(&own, now).is_ok());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_data_api_answers_a_token_of_another_service_with_the_rows_of_its_user() {
    let Ok(url) = std::env::var("AM_TEST_SUPABASE_DB") else { return };
    let pair = rsa_pair();
    let published: Published = Arc::new(parking_lot::Mutex::new(vec![rsa_jwk(&pair, "r1")]));
    let (_base, realm, _seen) = issuer(published).await;
    let (_app, context) = project(&realm, &url);
    assert_eq!(context.keys.third_party.read().await, Vec::<String>::new());
    let table = format!("tp_notes_{}", &uuid::Uuid::new_v4().simple().to_string()[..8]);
    for statement in [
        format!("create table public.{table} (id int primary key, owner text, note text)"),
        format!("alter table public.{table} enable row level security"),
        format!("create policy own on public.{table} for select to authenticated using (owner = auth.jwt() ->> 'sub')"),
        format!("grant select on public.{table} to anon, authenticated"),
        format!("insert into public.{table} values (1, 'user-1', 'mine'), (2, 'user-2', 'theirs')"),
    ] {
        let made = context.sql(&statement, &[]).await;
        assert!(made.is_ok(), "{statement} : {made:?}");
    }
    let _ = context.reload_schema_cache().await;
    let now = chrono::Utc::now().timestamp();
    let key = context.keys.publishable[0].clone();
    let token =
        rsa_token(&pair, "r1", &json!({ "iss": realm, "sub": "user-1", "role": "authenticated", "exp": now + 600 }));
    let path = format!("/rest/v1/{table}");
    let read = |headers: Vec<(&str, String)>| {
        let headers: Vec<(&str, &str)> = headers.iter().map(|(name, value)| (*name, value.as_str())).collect();
        asked(&path, "select=note&order=id", &headers)
    };
    let as_user = handle_whole(
        &context,
        &read(vec![("apikey", key.clone()), ("authorization", format!("Bearer {token}"))]),
        &path,
        now,
    )
    .await;
    let as_anon = handle_whole(&context, &read(vec![("apikey", key.clone())]), &path, now).await;
    let expired = |ago: i64| {
        let claims = json!({ "iss": realm, "sub": "user-1", "role": "authenticated", "exp": now - ago });
        read(vec![("apikey", key.clone()), ("authorization", format!("Bearer {}", rsa_token(&pair, "r1", &claims)))])
    };
    let as_late = handle_whole(&context, &expired(10), &path, now).await;
    let as_old = handle_whole(&context, &expired(60), &path, now).await;
    let _ = context.sql(&format!("drop table public.{table}"), &[]).await;
    assert_eq!(
        (as_user.status, String::from_utf8_lossy(&as_user.body).into_owned()),
        (200, r#"[{"note":"mine"}]"#.to_owned())
    );
    assert_eq!((as_anon.status, String::from_utf8_lossy(&as_anon.body).into_owned()), (200, "[]".to_owned()));
    // PostgREST gives `exp` 30 seconds of leeway, to a token of another service too : 10 seconds after, the rows of its
    // user ; a minute after, 401 `JWT expired`, never the rows of the visitor of the `apikey`.
    assert_eq!(
        (as_late.status, String::from_utf8_lossy(&as_late.body).into_owned()),
        (200, r#"[{"note":"mine"}]"#.to_owned())
    );
    assert_eq!(
        (as_old.status, String::from_utf8_lossy(&as_old.body).into_owned()),
        (401, r#"{"code":"PGRST303","details":null,"hint":null,"message":"JWT expired"}"#.to_owned())
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_data_api_refuses_an_expired_token_of_another_service_after_the_leeway_of_postgrest() {
    let pair = rsa_pair();
    let published: Published = Arc::new(parking_lot::Mutex::new(vec![rsa_jwk(&pair, "r1")]));
    let (_base, realm, _seen) = issuer(published).await;
    let (_app, context) = project(&realm, "postgresql://postgres:postgres@127.0.0.1:1/postgres");
    assert_eq!(context.keys.third_party.read().await, Vec::<String>::new());
    let now = chrono::Utc::now().timestamp();
    let key = context.keys.publishable[0].clone();
    let expired = |ago: i64| {
        let claims = json!({ "iss": realm, "sub": "user-1", "role": "authenticated", "exp": now - ago });
        format!("Bearer {}", rsa_token(&pair, "r1", &claims))
    };
    // Supabase's PostgREST (v16.7, the key of the issuer in its JWKS, as the CLI gives it) takes a token of another
    // service 29 seconds after its `exp` and refuses it 31 seconds after : the leeway of the project's own tokens.
    let late = context.keys.caller(Some(&key), Some(&expired(29)), now).expect("inside the leeway");
    assert_eq!((late.role.as_str(), late.user_id()), ("authenticated", Some("user-1")));
    // Past it : 401 in PostgREST's words, before the database is asked, and never as the visitor of the `apikey`.
    for ago in [31, 3600] {
        let old = handle_whole(
            &context,
            &asked("/rest/v1/notes", "select=note", &[("apikey", &key), ("authorization", &expired(ago))]),
            "/rest/v1/notes",
            now,
        )
        .await;
        assert_eq!(
            (old.status, String::from_utf8_lossy(&old.body).into_owned()),
            (401, r#"{"code":"PGRST303","details":null,"hint":null,"message":"JWT expired"}"#.to_owned()),
            "{ago} seconds after its exp"
        );
    }
}
