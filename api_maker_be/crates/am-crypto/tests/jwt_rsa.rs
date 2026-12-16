//! Tokens signed with keys of RSA, verified as `jsonwebtoken` verifies them (`tests/data/jwt_rsa.json`, recorded
//! with `jsonwebtoken` 9.0.0).

use am_crypto::jwt::{RsaKey, VerifyOptions, verify_rsa};
use serde_json::Value;

#[test]
fn tokens_of_rsa_are_verified_as_jsonwebtoken_verifies_them() {
    let text =
        std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/jwt_rsa.json")).expect("the vectors");
    let vectors: Value = serde_json::from_str(&text).expect("JSON");
    let now = vectors["now"].as_i64().expect("a time");
    for case in vectors["cases"].as_array().expect("cases") {
        let name = case["name"].as_str().expect("a name");
        let key = RsaKey::of_jwk(case["key"]["n"].as_str().expect("n"), case["key"]["e"].as_str().expect("e"))
            .expect("a key");
        let options = VerifyOptions {
            issuer: case["issuer"].as_str().map(|issuer| vec![issuer.to_owned()]),
            audience: case["audience"].as_str().map(|audience| vec![audience.to_owned()]),
            max_age: case["maxAge"].as_i64(),
            ..VerifyOptions::default()
        };
        let verified = verify_rsa(case["token"].as_str().expect("a token"), &key, &options, now);
        match case["error"].as_str() {
            Some(error) => assert_eq!(verified.map_err(|error| error.to_string()), Err(error.to_owned()), "{name}"),
            None => assert_eq!(verified.expect(name), case["payload"], "{name}"),
        }
    }
}
