//! OpenID Connect : the keys of every kind an issuer publishes, the checks of the claims, and an issuer found and its
//! tokens checked over HTTP (a server of the test).

use std::sync::Arc;

use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use serde_json::{Map, Value, json};

use super::*;
use crate::testing::{mock_http, mock_json};

/// The key of RSA of the tests (`supabase/testdata/idp_key.pem`, PKCS#8).
pub(crate) fn rsa_pair() -> ring::signature::RsaKeyPair {
    let pem = include_str!("supabase/testdata/idp_key.pem");
    let body: String = pem.lines().filter(|line| !line.starts_with("-----")).collect();
    let der = STANDARD.decode(body).expect("Base64");
    ring::signature::RsaKeyPair::from_pkcs8(&der).expect("the key of the tests")
}

/// The public key of [`rsa_pair`] as a JWK.
pub(crate) fn rsa_jwk(pair: &ring::signature::RsaKeyPair, kid: &str) -> Value {
    let public: ring::signature::RsaPublicKeyComponents<Vec<u8>> = pair.public().into();
    json!({ "kid": kid, "kty": "RSA", "alg": "RS256", "use": "sig", "n": URL_SAFE_NO_PAD.encode(&public.n), "e": URL_SAFE_NO_PAD.encode(&public.e) })
}

/// A token of these claims signed RS256.
pub(crate) fn rsa_token(pair: &ring::signature::RsaKeyPair, kid: &str, claims: &Value) -> String {
    let header = json!({ "alg": "RS256", "kid": kid, "typ": "JWT" });
    let input =
        format!("{}.{}", URL_SAFE_NO_PAD.encode(header.to_string()), URL_SAFE_NO_PAD.encode(claims.to_string()));
    let mut signature = vec![0_u8; pair.public().modulus_len()];
    pair.sign(&ring::signature::RSA_PKCS1_SHA256, &ring::rand::SystemRandom::new(), input.as_bytes(), &mut signature)
        .expect("signed");
    format!("{input}.{}", URL_SAFE_NO_PAD.encode(signature))
}

fn object(value: Value) -> Map<String, Value> {
    match value {
        Value::Object(map) => map,
        _ => Map::new(),
    }
}

/// The signing input and the signature of a token.
fn split(token: &str) -> (String, Vec<u8>) {
    let (signed, signature) = token.rsplit_once('.').expect("a token");
    (signed.to_owned(), URL_SAFE_NO_PAD.decode(signature).expect("Base64"))
}

#[test]
fn keys_of_every_kind_verify_what_they_signed_and_nothing_else() {
    // ES256 : the key of P-256 Supabase signs its own tokens with.
    let ec = am_crypto::jws::EcKey::generate("e1").expect("a key");
    let token = am_crypto::jws::sign_es256(&object(json!({ "sub": "a" })), &ec).expect("signed");
    let (signed, signature) = split(&token);
    let jwk = ec.public_jwk();
    assert!(key_verifies(&jwk, "ES256", signed.as_bytes(), &signature));
    assert!(!key_verifies(&jwk, "ES256", format!("{signed}x").as_bytes(), &signature));
    assert!(!key_verifies(&jwk, "RS256", signed.as_bytes(), &signature), "a key of P-256 checks no RS256");
    // RS256 : Google's, Apple's, Microsoft's, Keycloak's by default.
    let pair = rsa_pair();
    let token = rsa_token(&pair, "r1", &json!({ "sub": "b" }));
    let (signed, signature) = split(&token);
    let jwk = rsa_jwk(&pair, "r1");
    assert!(key_verifies(&jwk, "RS256", signed.as_bytes(), &signature));
    assert!(!key_verifies(&jwk, "RS512", signed.as_bytes(), &signature), "another hash, another signature");
    let mut changed = signature;
    changed[10] ^= 1;
    assert!(!key_verifies(&jwk, "RS256", signed.as_bytes(), &changed));
    // EdDSA.
    let document = ring::signature::Ed25519KeyPair::generate_pkcs8(&ring::rand::SystemRandom::new()).expect("a key");
    let ed = ring::signature::Ed25519KeyPair::from_pkcs8(document.as_ref()).expect("read");
    use ring::signature::KeyPair as _;
    let jwk = json!({ "kty": "OKP", "crv": "Ed25519", "x": URL_SAFE_NO_PAD.encode(ed.public_key().as_ref()) });
    let signed = b"header.payload";
    let signature = ed.sign(signed);
    assert!(key_verifies(&jwk, "EdDSA", signed, signature.as_ref()));
    assert!(!key_verifies(&jwk, "EdDSA", b"header.other", signature.as_ref()));
    // What no key may check : `none`, a secret's algorithm.
    assert!(!key_verifies(&json!({ "kty": "oct", "k": "c2VjcmV0" }), "HS256", signed, b"x"));
}

#[test]
fn the_claims_of_a_token_are_checked() {
    let claims = object(json!({ "iss": "https://issuer.test/", "aud": ["one", "two"], "exp": 1000, "nbf": 900 }));
    let checks = |issuers: &[&str], audiences: &[&str], now: i64| Checks {
        issuers: issuers.iter().map(|text| (*text).to_owned()).collect(),
        audiences: audiences.iter().map(|text| (*text).to_owned()).collect(),
        access_token: None,
        now,
    };
    assert_eq!(check_claims(&claims, &checks(&["https://issuer.test"], &["two"], 950)), Ok(()));
    assert_eq!(check_claims(&claims, &checks(&[], &[], 950)), Ok(()), "nothing asked, nothing checked");
    assert_eq!(
        check_claims(&claims, &checks(&["https://other.test"], &[], 950)),
        Err(Refused::Issuer("https://issuer.test/".to_owned()))
    );
    assert_eq!(check_claims(&claims, &checks(&[], &["three"], 950)), Err(Refused::Audience("one, two".to_owned())));
    assert_eq!(check_claims(&claims, &checks(&[], &[], 999)), Ok(()));
    assert_eq!(check_claims(&claims, &checks(&[], &[], 1000)), Err(Refused::Expired));
    let endless = object(json!({ "iss": "https://issuer.test/" }));
    assert_eq!(check_claims(&endless, &checks(&[], &[], 950)), Err(Refused::Expired), "an ID token says when it ends");
    assert_eq!(check_claims(&claims, &checks(&[], &[], 600)), Ok(()), "the clock of the issuer may be 5 minutes ahead");
    assert_eq!(check_claims(&claims, &checks(&[], &[], 599)), Err(Refused::NotYet));
    assert_eq!(audiences_of(&object(json!({ "aud": "solo" }))), vec!["solo".to_owned()]);
}

/// The example of OpenID Connect Core (appendix A.3) : `at_hash` of its access token.
#[test]
fn at_hash_is_the_left_half_of_the_hash_of_the_access_token() {
    let access = "jHkWEdUXMU1BwAsC4vtUsZwnNvTIxEl0z9K3vx5KF0Y";
    assert!(access_token_matches("RS256", access, "77QmUPtjPfzWtF2AnpK9RQ"));
    assert!(!access_token_matches("RS256", "another", "77QmUPtjPfzWtF2AnpK9RQ"));
    assert!(!access_token_matches("RS512", access, "77QmUPtjPfzWtF2AnpK9RQ"), "the hash of the algorithm");
}

/// An issuer published by a server of the test : its document is read once, its keys once, and once more for a key
/// it added since ; a token signed by a key it does not publish, or by another issuer, is refused.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_issuer_is_found_and_its_tokens_are_checked() {
    let first = Arc::new(parking_lot::Mutex::new(am_crypto::jws::EcKey::generate("k1").expect("a key")));
    let published = Arc::new(parking_lot::Mutex::new(vec![first.lock().public_jwk()]));
    let issuer_cell = Arc::new(parking_lot::Mutex::new(String::new()));
    let keys = Arc::clone(&published);
    let named = Arc::clone(&issuer_cell);
    let (base, seen) = mock_http(move |asked| match asked.path.as_str() {
        "/realm/.well-known/openid-configuration" => {
            let issuer = named.lock().clone();
            mock_json(
                200,
                &json!({ "issuer": issuer, "jwks_uri": format!("{issuer}/certs"), "token_endpoint": format!("{issuer}/token"),
                    "id_token_signing_alg_values_supported": ["RS256", "ES256", "none"] }),
            )
        }
        "/realm/certs" => mock_json(200, &json!({ "keys": keys.lock().clone() })),
        _ => mock_json(404, &json!({})),
    })
    .await;
    let issuer = format!("{base}/realm");
    *issuer_cell.lock() = issuer.clone();
    forget(&base);
    let discovery = discover(&issuer).await.expect("found");
    assert_eq!(discovery.jwks_uri, format!("{issuer}/certs"));
    assert_eq!(discovery.token_endpoint.as_deref(), Some(format!("{issuer}/token").as_str()));
    discover(&issuer).await.expect("kept");
    let now = chrono::Utc::now().timestamp();
    let claims = json!({ "iss": issuer, "aud": "client", "sub": "u1", "exp": now + 60 });
    let token = am_crypto::jws::sign_es256(&object(claims.clone()), &first.lock()).expect("signed");
    let checks =
        Checks { issuers: vec![issuer.clone()], audiences: vec!["client".to_owned()], access_token: None, now };
    let read = verify(&token, &discovery, &checks).await.expect("taken");
    assert_eq!(read.get("sub"), Some(&json!("u1")));
    verify(&token, &discovery, &checks).await.expect("taken again");
    let count = |path: &str| seen.lock().iter().filter(|asked| asked.path == path).count();
    assert_eq!(count("/realm/.well-known/openid-configuration"), 1, "the document is kept");
    assert_eq!(count("/realm/certs"), 1, "the keys are kept");
    // A key the issuer added since : its keys are read again, once.
    let second = am_crypto::jws::EcKey::generate("k2").expect("a key");
    published.lock().push(second.public_jwk());
    let token = am_crypto::jws::sign_es256(&object(claims.clone()), &second).expect("signed");
    // The keys were read a moment ago : they are read again only after a minute.
    assert_eq!(verify(&token, &discovery, &checks).await, Err(Refused::NoKey("k2".to_owned())));
    forget(&base);
    verify(&token, &discovery, &checks).await.expect("the new key");
    // A key of the same id the issuer does not have.
    let stranger = am_crypto::jws::EcKey::generate("k1").expect("a key");
    let forged = am_crypto::jws::sign_es256(&object(claims.clone()), &stranger).expect("signed");
    assert_eq!(verify(&forged, &discovery, &checks).await, Err(Refused::Signature));
    // Another audience.
    let other = Checks { audiences: vec!["another".to_owned()], ..checks.clone() };
    assert!(matches!(verify(&token, &discovery, &other).await, Err(Refused::Audience(_))));
    // `alg: none` is never taken.
    let unsigned =
        format!("{}.{}.", URL_SAFE_NO_PAD.encode(r#"{"alg":"none"}"#), URL_SAFE_NO_PAD.encode(claims.to_string()));
    assert_eq!(verify(&unsigned, &discovery, &checks).await, Err(Refused::Algorithm("none".to_owned())));
    // What the issuer does not say it signs with : `RS256` alone, when it says nothing.
    let silent = Discovery { algorithms: Vec::new(), ..(*discovery).clone() };
    assert_eq!(verify(&token, &silent, &checks).await, Err(Refused::Algorithm("ES256".to_owned())));
    // The access token beside it must be the one it is for.
    let mut with_hash = claims.clone();
    with_hash["at_hash"] = json!("77QmUPtjPfzWtF2AnpK9RQ");
    let with_hash = am_crypto::jws::sign_es256(&object(with_hash), &second).expect("signed");
    let access = |token: &str| Checks { access_token: Some(token.to_owned()), ..checks.clone() };
    let its = access("jHkWEdUXMU1BwAsC4vtUsZwnNvTIxEl0z9K3vx5KF0Y");
    assert!(verify(&with_hash, &discovery, &its).await.is_ok());
    assert_eq!(verify(&with_hash, &discovery, &access("another")).await, Err(Refused::AccessToken));
    assert!(verify(&with_hash, &discovery, &checks).await.is_ok(), "none beside it, nothing to compare");
    // A document which names another issuer is refused.
    forget(&base);
    assert!(discover(&format!("{base}/realm/")).await.is_ok(), "a slash at the end aside");
    forget(&base);
    *issuer_cell.lock() = "https://elsewhere.test".to_owned();
    assert!(discover(&issuer).await.unwrap_err().contains("did not match"));
}

#[tokio::test]
async fn a_document_somebody_named_is_read_at_a_public_address_alone() {
    let (base, seen) = mock_http(|_| mock_json(200, &json!({}))).await;
    let why = discover_at(&base, &format!("{base}/x"), false).await.unwrap_err();
    assert!(why.starts_with(&format!("oidc: discovery request to {base}/x failed: ")), "{why}");
    let secure = base.replace("http://", "https://");
    let why = discover_at(&secure, &format!("{secure}/x"), true).await.unwrap_err();
    assert!(why.ends_with("127.0.0.1 is no public address : it is not asked"), "{why}");
    assert!(seen.lock().is_empty(), "nobody was asked");
}
