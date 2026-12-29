//! The answers of each service of Supabase to tokens it refuses, and to tokens it takes : measured on Supabase CLI 3.6.0
//! (PostgREST v16.7, GoTrue v2.199.0, storage-api v1.106.5, edge-runtime v1.81.0, 16 Dec 2026), with the TeamBoard sample
//! and an issuer of `[auth.third_party]`. Each case is one such token ; the words below are the ones Supabase answered.
//! Where the engine answers otherwise on purpose (a key of an issuer signs the tokens of that issuer alone), the case says
//! so.

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use ring::signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair, RSA_PKCS1_SHA256, RsaKeyPair};
use serde_json::{Value, json};

use super::*;
use crate::oidc::tests::{rsa_jwk, rsa_pair};
use hmac::Mac as _;

const SECRET: &[u8] = b"super-secret-jwt-token-with-at-least-32-characters-long";
const ISSUER: &str = "http://127.0.0.1:54330/directory";
const NOW: i64 = 1_800_000_000;

/// What a service answers : the claims were taken, or its words.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Said {
    Taken,
    Words(String),
}

use Said::{Taken, Words};

fn words(text: &str) -> Said {
    Words(text.to_owned())
}

/// The key of the project, by its id.
type Own = [(String, OwnKey); 1];

/// The keys of the cases : the secret, a key of the project (`project`), and the directory's key (`directory-1`).
struct Bench {
    project: am_crypto::jws::EcKey,
    stranger: am_crypto::jws::EcKey,
    directory: RsaKeyPair,
    outside: Vec<(String, Value)>,
}

impl Bench {
    fn new() -> Self {
        let directory = rsa_pair();
        let outside = vec![(ISSUER.to_owned(), rsa_jwk(&directory, "directory-1"))];
        Self {
            project: am_crypto::jws::EcKey::generate("project").expect("a key"),
            stranger: am_crypto::jws::EcKey::generate("stranger").expect("a key"),
            directory,
            outside,
        }
    }

    fn keys(&self) -> (Own, Vec<(String, Value)>) {
        (own(&self.project), self.outside.clone())
    }

    fn es256(&self, key: &am_crypto::jws::EcKey, header: &Value, claims: &Value) -> String {
        let input = format!("{}.{}", b64(&header.to_string()), b64(&claims.to_string()));
        let rng = ring::rand::SystemRandom::new();
        let pair = EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, key.pkcs8(), &rng).expect("the key");
        let signature = pair.sign(&rng, input.as_bytes()).expect("signed");
        format!("{input}.{}", URL_SAFE_NO_PAD.encode(signature.as_ref()))
    }

    fn rs256(&self, header: &Value, claims: &Value) -> String {
        let input = format!("{}.{}", b64(&header.to_string()), b64(&claims.to_string()));
        let mut signature = vec![0_u8; self.directory.public().modulus_len()];
        self.directory
            .sign(&RSA_PKCS1_SHA256, &ring::rand::SystemRandom::new(), input.as_bytes(), &mut signature)
            .expect("signed");
        format!("{input}.{}", URL_SAFE_NO_PAD.encode(signature))
    }
}

/// A key as the one of the project, whose id is `project`.
fn own(key: &am_crypto::jws::EcKey) -> [(String, OwnKey); 1] {
    [("project".to_owned(), OwnKey::of(&key.public_jwk()))]
}

fn b64(text: &str) -> String {
    URL_SAFE_NO_PAD.encode(text)
}

/// A token signed with HMAC : the header and the claims as they are written.
fn hmac(header: &str, claims: &str, secret: &[u8], bits: u16) -> String {
    let input = format!("{}.{}", b64(header), b64(claims));
    let signature = match bits {
        512 => {
            let mut mac = <Hmac<sha2::Sha512> as KeyInit>::new_from_slice(secret).expect("a key");
            mac.update(input.as_bytes());
            mac.finalize().into_bytes().to_vec()
        }
        _ => {
            let mut mac = <Hmac<sha2::Sha256> as KeyInit>::new_from_slice(secret).expect("a key");
            mac.update(input.as_bytes());
            mac.finalize().into_bytes().to_vec()
        }
    };
    format!("{input}.{}", URL_SAFE_NO_PAD.encode(signature))
}

fn claims(more: &Value) -> Value {
    let mut claims = json!({ "sub": "00000000-0000-4000-8000-000000000001", "role": "authenticated", "aud": "authenticated", "iat": NOW, "exp": NOW + 3600 });
    if let (Some(claims), Some(more)) = (claims.as_object_mut(), more.as_object()) {
        for (name, value) in more {
            if value.is_null() {
                claims.remove(name);
            } else {
                claims.insert(name.clone(), value.clone());
            }
        }
    }
    claims
}

fn hs256(more: &Value) -> String {
    hmac(r#"{"alg":"HS256","typ":"JWT"}"#, &claims(more).to_string(), SECRET, 256)
}

/// What each service says of one token : PostgREST (`Ok`, or code, message, details), Auth, Storage, Edge Runtime.
struct Case {
    name: &'static str,
    token: String,
    rest: Result<(), (&'static str, &'static str, Option<&'static str>)>,
    auth: Said,
    storage: Said,
    function: Result<(), FunctionRefusal>,
}

const NO_KEY: (&str, &str, Option<&str>) =
    ("PGRST301", "No suitable key or wrong key type", Some("No suitable key was found to decode the JWT"));
const NO_KEY_DECODED: (&str, &str, Option<&str>) =
    ("PGRST301", "No suitable key or wrong key type", Some("None of the keys was able to decode the JWT"));
const CRYPTO: (&str, &str, Option<&str>) = ("PGRST301", "JWT cryptographic operation failed", None);
const UNKNOWN_DIRECTORY: &str =
    "token is unverifiable: error while executing keyfunc: unrecognized JWT kid directory-1 for algorithm RS256";

fn uint8array(algorithm: &str) -> Said {
    Words(format!(
        "Key for the {algorithm} algorithm must be one of type CryptoKey, KeyObject, or JSON Web Key. Received an instance of Uint8Array"
    ))
}

fn cases(bench: &Bench) -> Vec<Case> {
    let random_rsa = |header: &Value, claims: &Value| {
        let input = format!("{}.{}", b64(&header.to_string()), b64(&claims.to_string()));
        format!("{input}.{}", URL_SAFE_NO_PAD.encode([7_u8; 256]))
    };
    let directory = |more: &Value| {
        let mut claims =
            json!({ "iss": ISSUER, "sub": "directory|ada", "role": "authenticated", "iat": NOW, "exp": NOW + 3600 });
        if let (Some(claims), Some(more)) = (claims.as_object_mut(), more.as_object()) {
            claims.extend(more.clone());
        }
        bench.rs256(&json!({ "alg": "RS256", "typ": "JWT", "kid": "directory-1" }), &claims)
    };
    let signed_hs256 = hs256(&json!({}));
    let (signed, _) = signed_hs256.rsplit_once('.').expect("three parts");
    vec![
        Case {
            name: "one part",
            token: "abc".to_owned(),
            rest: Err(("PGRST301", "Expected 3 parts in JWT; got 1", None)),
            auth: words("token is malformed: token contains an invalid number of segments"),
            storage: words("Invalid Compact JWS"),
            function: Err(FunctionRefusal::Format),
        },
        Case {
            name: "two parts",
            token: "abc.def".to_owned(),
            rest: Err(("PGRST301", "Expected 3 parts in JWT; got 2", None)),
            auth: words("token is malformed: token contains an invalid number of segments"),
            storage: words("Invalid Compact JWS"),
            function: Err(FunctionRefusal::Format),
        },
        Case {
            name: "four parts",
            token: format!("{signed_hs256}.more"),
            rest: Err(("PGRST301", "Expected 3 parts in JWT; got 4", None)),
            auth: words("token is malformed: token contains an invalid number of segments"),
            storage: words("Invalid Compact JWS"),
            function: Err(FunctionRefusal::Format),
        },
        Case {
            name: "three parts of garbage",
            token: "abc.def.ghi".to_owned(),
            rest: Err(CRYPTO),
            auth: words(
                "token is malformed: could not JSON decode header: invalid character 'i' looking for beginning of value",
            ),
            storage: words("JWS Protected Header is invalid"),
            function: Err(FunctionRefusal::Format),
        },
        Case {
            name: "a header which is no JSON",
            token: format!("{}.{}.{}", b64("not json"), b64(&claims(&json!({})).to_string()), b64("sig")),
            rest: Err(CRYPTO),
            auth: words(
                "token is malformed: could not JSON decode header: invalid character 'o' in literal null (expecting 'u')",
            ),
            storage: words("JWS Protected Header is invalid"),
            function: Err(FunctionRefusal::Format),
        },
        Case {
            name: "a header with a comma after its last value",
            token: format!("{}.{}.{}", b64(r#"{"alg":"HS256",}"#), b64(&claims(&json!({})).to_string()), b64("sig")),
            rest: Err(CRYPTO),
            auth: words(
                "token is malformed: could not JSON decode header: invalid character '}' looking for beginning of object key string",
            ),
            storage: words("JWS Protected Header is invalid"),
            function: Err(FunctionRefusal::Format),
        },
        Case {
            name: "a header which is a JSON array",
            token: format!("{}.{}.{}", b64("[1,2]"), b64(&claims(&json!({})).to_string()), b64("sig")),
            rest: Err(CRYPTO),
            auth: words(
                "token is malformed: could not JSON decode header: json: cannot unmarshal array into Go value of type map[string]interface {}",
            ),
            storage: words("JWS \"alg\" (Algorithm) Header Parameter missing or invalid"),
            function: Err(FunctionRefusal::Format),
        },
        Case {
            name: "a header with a character which is no Base64",
            token: format!("ey*J.{}.{}", b64(&claims(&json!({})).to_string()), b64("sig")),
            rest: Err(CRYPTO),
            auth: words("token is malformed: could not base64 decode header: illegal base64 data at input byte 2"),
            storage: words("JWS Protected Header is invalid"),
            function: Err(FunctionRefusal::Format),
        },
        Case {
            name: "a signature with a character which is no Base64",
            token: format!("{signed}.ab*cd"),
            rest: Err(CRYPTO),
            auth: words("token is malformed: could not base64 decode signature: illegal base64 data at input byte 2"),
            storage: words("Failed to base64url decode the signature"),
            function: Err(FunctionRefusal::Symmetric),
        },
        Case {
            name: "no alg",
            token: hmac(r#"{"typ":"JWT"}"#, &claims(&json!({})).to_string(), SECRET, 256),
            rest: Err(CRYPTO),
            auth: words("token is unverifiable: signing method (alg) is unspecified"),
            storage: words("JWS \"alg\" (Algorithm) Header Parameter missing or invalid"),
            function: Err(FunctionRefusal::Format),
        },
        Case {
            name: "alg XYZ",
            token: hmac(r#"{"alg":"XYZ","typ":"JWT"}"#, &claims(&json!({})).to_string(), SECRET, 256),
            rest: Err(CRYPTO),
            auth: words("token is unverifiable: signing method (alg) is unavailable"),
            storage: words("\"alg\" (Algorithm) Header Parameter value not allowed"),
            function: Err(FunctionRefusal::Algorithm("XYZ".to_owned())),
        },
        Case {
            name: "alg none",
            token: format!("{}.{}.", b64(r#"{"alg":"none","typ":"JWT"}"#), b64(&claims(&json!({})).to_string())),
            rest: Err((
                "PGRST301",
                "Wrong or unsupported encoding algorithm",
                Some("JWT is unsecured but expected 'alg' was not 'none'"),
            )),
            auth: words("token signature is invalid: signing method none is invalid"),
            storage: words("\"alg\" (Algorithm) Header Parameter value not allowed"),
            function: Err(FunctionRefusal::Algorithm("none".to_owned())),
        },
        Case {
            name: "HS256 signed with another secret",
            token: hmac(
                r#"{"alg":"HS256","typ":"JWT"}"#,
                &claims(&json!({})).to_string(),
                b"another-secret-another-secret-another-secret",
                256,
            ),
            rest: Err(NO_KEY_DECODED),
            auth: words("token signature is invalid: signature is invalid"),
            storage: words("signature verification failed"),
            function: Err(FunctionRefusal::Symmetric),
        },
        Case {
            name: "HS256 with a key id nobody has",
            token: hmac(r#"{"alg":"HS256","kid":"nobody","typ":"JWT"}"#, &claims(&json!({})).to_string(), SECRET, 256),
            rest: Err(NO_KEY),
            auth: Taken,
            storage: Taken,
            function: Ok(()),
        },
        Case {
            name: "HS512 signed with the secret",
            token: hmac(r#"{"alg":"HS512","typ":"JWT"}"#, &claims(&json!({})).to_string(), SECRET, 512),
            rest: Ok(()),
            auth: words("token signature is invalid: signing method HS512 is invalid"),
            storage: Taken,
            function: Err(FunctionRefusal::Algorithm("HS512".to_owned())),
        },
        Case {
            name: "ES256 with the key id of the project, another key",
            token: bench.es256(
                &bench.stranger,
                &json!({ "alg": "ES256", "kid": "project", "typ": "JWT" }),
                &claims(&json!({})),
            ),
            rest: Err(NO_KEY_DECODED),
            auth: words("token signature is invalid: crypto/ecdsa: verification error"),
            storage: words("signature verification failed"),
            function: Err(FunctionRefusal::Asymmetric),
        },
        Case {
            name: "ES256 with a key id nobody has",
            token: bench.es256(
                &bench.stranger,
                &json!({ "alg": "ES256", "kid": "nobody", "typ": "JWT" }),
                &claims(&json!({})),
            ),
            rest: Err(NO_KEY),
            auth: words(
                "token is unverifiable: error while executing keyfunc: unrecognized JWT kid nobody for algorithm ES256",
            ),
            storage: uint8array("ES256"),
            function: Err(FunctionRefusal::Asymmetric),
        },
        Case {
            name: "ES256 without a key id, another key",
            token: bench.es256(&bench.stranger, &json!({ "alg": "ES256", "typ": "JWT" }), &claims(&json!({}))),
            rest: Err(NO_KEY_DECODED),
            auth: words(
                "token is unverifiable: error while executing keyfunc: unrecognized JWT kid <nil> for algorithm ES256",
            ),
            storage: uint8array("ES256"),
            function: Err(FunctionRefusal::Asymmetric),
        },
        Case {
            name: "ES256 of the project",
            token: bench.es256(
                &bench.project,
                &json!({ "alg": "ES256", "kid": "project", "typ": "JWT" }),
                &claims(&json!({})),
            ),
            rest: Ok(()),
            auth: Taken,
            storage: Taken,
            function: Ok(()),
        },
        Case {
            name: "RS256 without a key id, another key",
            token: random_rsa(&json!({ "alg": "RS256", "typ": "JWT" }), &claims(&json!({}))),
            rest: Err(NO_KEY_DECODED),
            auth: words(
                "token is unverifiable: error while executing keyfunc: unrecognized JWT kid <nil> for algorithm RS256",
            ),
            storage: uint8array("RS256"),
            function: Err(FunctionRefusal::Asymmetric),
        },
        Case {
            name: "RS256 with a key id nobody has",
            token: random_rsa(&json!({ "alg": "RS256", "kid": "nobody", "typ": "JWT" }), &claims(&json!({}))),
            rest: Err(NO_KEY),
            auth: words(
                "token is unverifiable: error while executing keyfunc: unrecognized JWT kid nobody for algorithm RS256",
            ),
            storage: uint8array("RS256"),
            function: Err(FunctionRefusal::Asymmetric),
        },
        Case {
            name: "RS256 with a key id which is a number",
            token: random_rsa(&json!({ "alg": "RS256", "kid": 5, "typ": "JWT" }), &claims(&json!({}))),
            rest: Err(CRYPTO),
            auth: words(
                "token is unverifiable: error while executing keyfunc: unrecognized JWT kid 5 for algorithm RS256",
            ),
            storage: words("kid.startsWith is not a function"),
            function: Err(FunctionRefusal::Asymmetric),
        },
        Case {
            name: "RS256 with the key id of the project",
            token: random_rsa(&json!({ "alg": "RS256", "kid": "project", "typ": "JWT" }), &claims(&json!({}))),
            rest: Err(NO_KEY),
            auth: words("token signature is invalid: key is of invalid type: RSA verify expects *rsa.PublicKey"),
            storage: uint8array("RS256"),
            function: Err(FunctionRefusal::Asymmetric),
        },
        Case {
            name: "RS256 with the key id of the directory, another key",
            token: random_rsa(
                &json!({ "alg": "RS256", "kid": "directory-1", "typ": "JWT" }),
                &json!({ "iss": ISSUER, "sub": "x", "role": "authenticated", "exp": NOW + 3600 }),
            ),
            rest: Err(NO_KEY_DECODED),
            auth: words(UNKNOWN_DIRECTORY),
            storage: words("signature verification failed"),
            function: Err(FunctionRefusal::Asymmetric),
        },
        Case {
            name: "the directory : good",
            token: directory(&json!({})),
            rest: Ok(()),
            auth: words(UNKNOWN_DIRECTORY),
            storage: Taken,
            function: Ok(()),
        },
        Case {
            name: "the directory : expired",
            token: directory(&json!({ "iat": NOW - 7200, "exp": NOW - 3600 })),
            rest: Err(("PGRST303", "JWT expired", None)),
            auth: words(UNKNOWN_DIRECTORY),
            storage: words("\"exp\" claim timestamp check failed"),
            function: Err(FunctionRefusal::Asymmetric),
        },
        // Supabase takes it (PostgREST, Storage and the Edge Runtime check no `iss`) : the engine refuses it on purpose, a key
        // of an issuer signs the tokens of that issuer alone. Its words are the ones of a key which did not sign it.
        Case {
            name: "the directory : another issuer",
            token: directory(&json!({ "iss": "https://elsewhere.example.com" })),
            rest: Err(NO_KEY_DECODED),
            auth: words(UNKNOWN_DIRECTORY),
            storage: words("signature verification failed"),
            function: Err(FunctionRefusal::Asymmetric),
        },
        Case {
            name: "HS256 expired an hour ago",
            token: hs256(&json!({ "iat": NOW - 7200, "exp": NOW - 3600 })),
            rest: Err(("PGRST303", "JWT expired", None)),
            auth: words("token has invalid claims: token is expired"),
            storage: words("\"exp\" claim timestamp check failed"),
            function: Err(FunctionRefusal::Symmetric),
        },
        Case {
            name: "HS256 expired 10 seconds ago : PostgREST has 30 seconds of leeway",
            token: hs256(&json!({ "iat": NOW - 3600, "exp": NOW - 10 })),
            rest: Ok(()),
            auth: words("token has invalid claims: token is expired"),
            storage: words("\"exp\" claim timestamp check failed"),
            function: Err(FunctionRefusal::Symmetric),
        },
        Case {
            name: "HS256 expired 40 seconds ago",
            token: hs256(&json!({ "iat": NOW - 3600, "exp": NOW - 40 })),
            rest: Err(("PGRST303", "JWT expired", None)),
            auth: words("token has invalid claims: token is expired"),
            storage: words("\"exp\" claim timestamp check failed"),
            function: Err(FunctionRefusal::Symmetric),
        },
        Case {
            name: "HS256 not before an hour from now",
            token: hs256(&json!({ "nbf": NOW + 3600 })),
            rest: Err(("PGRST303", "JWT not yet valid", None)),
            auth: words("token has invalid claims: token is not valid yet"),
            storage: words("\"nbf\" claim timestamp check failed"),
            function: Err(FunctionRefusal::Symmetric),
        },
        Case {
            name: "HS256 issued an hour from now",
            token: hs256(&json!({ "iat": NOW + 3600 })),
            rest: Err(("PGRST303", "JWT issued at future", None)),
            auth: Taken,
            storage: Taken,
            function: Ok(()),
        },
        Case {
            name: "HS256 whose exp is a text",
            token: hs256(&json!({ "exp": "soon" })),
            rest: Err(("PGRST303", "The JWT 'exp' claim must be a number", None)),
            auth: words(
                "token is malformed: could not JSON decode claim: could not parse NumericData: json: cannot unmarshal string \"soon\" into Go value of type json.Number: invalid syntax",
            ),
            storage: words("\"exp\" claim must be a number"),
            function: Err(FunctionRefusal::Symmetric),
        },
        Case {
            name: "HS256 without exp",
            token: hs256(&json!({ "exp": null })),
            rest: Ok(()),
            auth: Taken,
            storage: Taken,
            function: Ok(()),
        },
        Case {
            name: "HS256 whose claims are no JSON",
            token: hmac(r#"{"alg":"HS256","typ":"JWT"}"#, "not json", SECRET, 256),
            rest: Err(("PGRST303", "Parsing claims failed", None)),
            auth: words(
                "token is malformed: could not JSON decode claim: invalid character 'o' in literal null (expecting 'u')",
            ),
            storage: words("JWT Claims Set must be a top-level JSON object"),
            function: Err(FunctionRefusal::Symmetric),
        },
        Case {
            name: "HS256 whose claims are a JSON array",
            token: hmac(r#"{"alg":"HS256","typ":"JWT"}"#, "[1,2]", SECRET, 256),
            rest: Err(("PGRST303", "Parsing claims failed", None)),
            auth: words(
                "token is malformed: could not JSON decode claim: json: cannot unmarshal array into Go value of type tokens.AccessTokenClaims",
            ),
            storage: words("JWT Claims Set must be a top-level JSON object"),
            function: Err(FunctionRefusal::Symmetric),
        },
        Case {
            name: "HS256 of the project",
            token: hs256(&json!({})),
            rest: Ok(()),
            auth: Taken,
            storage: Taken,
            function: Ok(()),
        },
    ]
}

#[test]
fn every_service_answers_each_token_as_supabase_does() {
    let bench = Bench::new();
    let (public, outside) = bench.keys();
    let keys = Keys { secret: SECRET, own: &public, outside: &outside };
    let auth_keys = Keys { secret: SECRET, own: &public, outside: &[] };
    let mut wrong = Vec::new();
    for case in cases(&bench) {
        let rest = postgrest(&case.token, &keys, NOW)
            .map(|_| ())
            .map_err(|error| (error.code.clone(), error.message.clone(), error.details.as_str().map(str::to_owned)));
        let expected = case
            .rest
            .map_err(|(code, message, details)| (code.to_owned(), message.to_owned(), details.map(str::to_owned)));
        if rest != expected {
            wrong.push(format!("{} : PostgREST {rest:?}, Supabase {expected:?}", case.name));
        }
        // The answer of a refusal has PostgREST's headers : the code, and the challenge which says why (measured on
        // PostgREST 16.7, 17 Dec 2026).
        if let (Err(refused), Err((code, message, _))) = (postgrest(&case.token, &keys, NOW), case.rest) {
            let headers = crate::supabase::Reply::of_error(&refused).headers;
            let wanted = [
                ("content-type".to_owned(), "application/json; charset=utf-8".to_owned()),
                ("proxy-status".to_owned(), format!("PostgREST; error={code}")),
                (
                    "www-authenticate".to_owned(),
                    format!("Bearer error=\"invalid_token\", error_description=\"{message}\""),
                ),
            ];
            if headers != wanted {
                wrong.push(format!("{} : PostgREST's headers {headers:?}, Supabase {wanted:?}", case.name));
            }
        }
        let said = |answer: Result<Map<String, Value>, String>| answer.map_or_else(Words, |_| Taken);
        let auth = said(gotrue(&case.token, &auth_keys, NOW));
        if auth != case.auth {
            wrong.push(format!("{} : Auth {auth:?}, Supabase {:?}", case.name, case.auth));
        }
        let storage = said(storage(&case.token, &keys, NOW));
        if storage != case.storage {
            wrong.push(format!("{} : Storage {storage:?}, Supabase {:?}", case.name, case.storage));
        }
        let function = edge_runtime(&case.token, &keys, NOW).map(|_| ());
        if function != case.function {
            wrong.push(format!("{} : Edge Runtime {function:?}, Supabase {:?}", case.name, case.function));
        }
    }
    assert!(wrong.is_empty(), "{} answer(s) differ :\n{}", wrong.len(), wrong.join("\n"));
}

/// Storage skips white space in a signature, and the Edge Runtime reads the header of a token of five parts.
#[test]
fn a_token_with_something_behind_it_is_refused_by_its_signature() {
    let secret = b"sample-secret-not-real-0123456789-0123456789";
    let keys = Keys { secret, own: &[], outside: &[] };
    let claims = json!({ "role": "authenticated", "sub": "x", "exp": NOW + 100 });
    let token = am_crypto::jws::sign_hs256(claims.as_object().unwrap(), secret);
    assert!(storage(&token, &keys, NOW).is_ok());
    assert_eq!(storage(&format!("{token} x"), &keys, NOW), Err("signature verification failed".to_owned()));
    assert_eq!(edge_runtime(&format!("{token}, Bearer {token}"), &keys, NOW), Err(FunctionRefusal::Symmetric));
    assert_eq!(edge_runtime(&format!("{token}.x"), &keys, NOW), Err(FunctionRefusal::Format));
}

#[test]
fn the_edge_runtime_says_each_refusal_with_its_code() {
    for (refusal, code, message) in [
        (FunctionRefusal::Format, "UNAUTHORIZED_INVALID_JWT_FORMAT", "Invalid JWT format"),
        (FunctionRefusal::Symmetric, "UNAUTHORIZED_JWT", "Invalid JWT"),
        (FunctionRefusal::Asymmetric, "UNAUTHORIZED_ASYMMETRIC_JWT", "Invalid JWT"),
        (
            FunctionRefusal::Algorithm("HS512".to_owned()),
            "UNAUTHORIZED_UNSUPPORTED_TOKEN_ALGORITHM",
            "Unsupported JWT algorithm HS512",
        ),
    ] {
        assert_eq!((refusal.code(), refusal.message().as_str()), (code, message));
    }
}

#[test]
fn go_says_where_json_goes_wrong_as_its_scanner_does() {
    for (text, expected) in [
        ("", Some("unexpected end of JSON input")),
        ("{\"a\":1}", None),
        ("  [1, -2.5e+3, true, false, null, \"x\\u00e9\\n\"]  ", None),
        ("ix", Some("invalid character 'i' looking for beginning of value")),
        ("not json", Some("invalid character 'o' in literal null (expecting 'u')")),
        ("tru", Some("unexpected end of JSON input")),
        ("fals3", Some("invalid character '3' in literal false (expecting 'e')")),
        ("{\"alg\":\"HS256\",}", Some("invalid character '}' looking for beginning of object key string")),
        ("{\"a\" 1}", Some("invalid character '1' after object key")),
        ("{\"a\":1 \"b\":2}", Some("invalid character '\"' after object key:value pair")),
        ("[1 2]", Some("invalid character '2' after array element")),
        ("{\"a\":1}x", Some("invalid character 'x' after top-level value")),
        ("-x", Some("invalid character 'x' in numeric literal")),
        ("1.x", Some("invalid character 'x' after decimal point in numeric literal")),
        ("1ex", Some("invalid character 'x' in exponent of numeric literal")),
        ("\"a\\x\"", Some("invalid character 'x' in string escape code")),
        ("\"\\u12g4\"", Some("invalid character 'g' in \\u hexadecimal character escape")),
        ("\"a\nb\"", Some("invalid character '\\n' in string literal")),
        ("'a'", Some("invalid character '\\'' looking for beginning of value")),
        ("\u{1}", Some("invalid character '\\x01' looking for beginning of value")),
        ("{\"a\":1", Some("unexpected end of JSON input")),
    ] {
        assert_eq!(go_json_fault(text.as_bytes()).as_deref(), expected, "{text:?}");
    }
    // A byte of the second half of Latin-1 is a character to Go : printable, or escaped.
    assert_eq!(go_json_fault(&[0xe9]).as_deref(), Some("invalid character 'é' looking for beginning of value"));
    assert_eq!(go_json_fault(&[0x85]).as_deref(), Some("invalid character '\\u0085' looking for beginning of value"));
}

#[test]
fn go_says_where_base64_goes_wrong_as_its_decoder_does() {
    assert_eq!(go_base64("eyJhIjoxfQ"), Ok(br#"{"a":1}"#.to_vec()));
    assert_eq!(go_base64("eyJhIjoxfQ=="), Err(10), "no padding");
    assert_eq!(go_base64("eyJh\nIjox\r\nfQ"), Ok(br#"{"a":1}"#.to_vec()), "newlines are passed over");
    assert_eq!(go_base64("abc"), Ok(vec![0x69, 0xb7]));
    assert_eq!(go_base64("ey*J"), Err(2));
    assert_eq!(go_base64("ab*cd"), Err(2));
    // What Auth 2.200 says of the token `x.y.z` : « could not base64 decode header: illegal base64 data at input byte 0 ».
    assert_eq!(go_base64("x"), Err(0), "one character alone");
    assert_eq!(go_base64("abcde"), Err(4), "one character of a last quantum");
    assert_eq!(go_base64("ab=c"), Err(2), "padding in the middle");
    assert_eq!(go_base64("abc="), Err(3), "padding at the end");
    assert_eq!(go_base64(""), Ok(Vec::new()));
}

#[test]
fn go_prints_numbers_as_its_v_does() {
    for (value, expected) in
        [(5.0, "5"), (1.5, "1.5"), (123_456.0, "123456"), (1_000_000.0, "1e+06"), (0.000_01, "1e-05"), (-2.0, "-2")]
    {
        assert_eq!(go_float(value), expected);
    }
    assert_eq!(go_value(None), "<nil>");
    assert_eq!(go_value(Some(&json!("k1"))), "k1");
    assert_eq!(go_quote("so\"on\u{1}"), "\"so\\\"on\\x01\"");
}

/// The curve is asked about a signature once, and about a wrong one every time ; another key, text or signature is another one.
#[test]
fn a_signature_is_checked_once_and_a_wrong_one_every_time() {
    let asked = std::cell::Cell::new(0);
    let checks = |of: [&[u8]; 3], right: bool| {
        Checked::once(of, || {
            asked.set(asked.get() + 1);
            right
        })
    };
    let own: &[u8] = b"a key of this test alone";
    assert!(checks([own, b"text", b"signature"], true) && checks([own, b"text", b"signature"], false));
    assert_eq!(asked.get(), 1, "the second time it is known");
    for of in [
        [own, b"text", b"signaturE"],
        [own, b"texT", b"signature"],
        [b"another key", b"text", b"signature"],
        // The same bytes, cut elsewhere.
        [own, b"tex", b"tsignature"],
    ] {
        let before = asked.get();
        assert!(!checks(of, false) && !checks(of, false));
        assert_eq!(asked.get(), before + 2, "a wrong one is not kept");
    }
    // It never grows : the older half goes when the new one is full, what is in use stays.
    let mut kept = Checked::default();
    for at in 0..Checked::MOST * 3 {
        let mut digest = [0; 32];
        digest[..8].copy_from_slice(&at.to_le_bytes());
        kept.keep(digest);
    }
    assert!(kept.new.len() + kept.older.len() <= Checked::MOST * 2);
}

/// A token whose signature is known is refused as before once it ended, or with another payload.
#[test]
fn a_known_signature_makes_no_token_valid_for_longer() {
    let bench = Bench::new();
    let (public, outside) = bench.keys();
    let keys = Keys { secret: SECRET, own: &public, outside: &outside };
    let header = json!({ "alg": "ES256", "typ": "JWT", "kid": "project" });
    let token =
        bench.es256(&bench.project, &header, &json!({ "sub": "ann", "role": "authenticated", "exp": NOW + 60 }));
    for _ in 0..2 {
        assert_eq!(gotrue(&token, &keys, NOW).expect("taken")["sub"], "ann");
        assert!(postgrest(&token, &keys, NOW).is_ok() && storage(&token, &keys, NOW).is_ok());
    }
    assert_eq!(gotrue(&token, &keys, NOW + 60), Err("token has invalid claims: token is expired".to_owned()));
    assert!(postgrest(&token, &keys, NOW + 600).is_err());
    let parts: Vec<&str> = token.split('.').collect();
    let other = format!("{}.{}.{}", parts[0], b64(r#"{"sub":"bob","role":"service_role","exp":4000000000}"#), parts[2]);
    assert_eq!(
        gotrue(&other, &keys, NOW),
        Err("token signature is invalid: crypto/ecdsa: verification error".to_owned())
    );
    // The same id, another key : what is known of the first one says nothing of it.
    let stranger = own(&bench.stranger);
    let rotated = Keys { secret: SECRET, own: &stranger, outside: &outside };
    assert!(gotrue(&token, &rotated, NOW).is_err());
}
