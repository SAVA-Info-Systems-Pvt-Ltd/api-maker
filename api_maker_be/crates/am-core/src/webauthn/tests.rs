//! WebAuthn : credentials made and used by an authenticator of the tests, and what a relying party refuses.

use serde_json::json;

use super::cbor::{self, Cbor};
use super::testing::Authenticator;
use super::*;

fn party() -> RelyingParty {
    RelyingParty {
        id: "app.example.test".to_owned(),
        name: "App".to_owned(),
        origins: vec!["https://app.example.test".to_owned()],
    }
}

const ORIGIN: &str = "https://app.example.test";

#[test]
fn a_credential_is_made_and_signs_in() {
    let party = party();
    let mut authenticator = Authenticator::new();
    let challenge = challenge();
    assert_eq!(challenge.len(), 32);
    let made = authenticator.register(&party.id, ORIGIN, &b64(&challenge));
    let registered = verify_registration(&party, &challenge, &made, true).expect("registered");
    assert_eq!(registered.credential_id, authenticator.credential_id);
    assert_eq!(registered.public_key, authenticator.cose_key());
    assert_eq!(registered.attestation_type, "none");
    assert_eq!(registered.aaguid, [0xad; 16]);
    assert!(registered.backup_eligible && registered.backed_up && registered.user_verified);
    assert_eq!(registered.transports, vec!["internal".to_owned(), "hybrid".to_owned()]);
    let second = super::challenge();
    let handle = b"user-1";
    let used = authenticator.assert(&party.id, ORIGIN, &b64(&second), Some(handle));
    let asserted = verify_assertion(&party, &second, &used, &registered.public_key, 0, true).expect("signed in");
    assert_eq!(asserted.sign_count, 1);
    assert_eq!(asserted.user_handle.as_deref(), Some(&handle[..]));
    assert!(!asserted.clone_warning);
    assert_eq!(credential_id_of(&used), Some(authenticator.credential_id.clone()));
    // A counter which does not go up : the credential may have been copied.
    let third = super::challenge();
    let used = authenticator.assert(&party.id, ORIGIN, &b64(&third), None);
    assert!(verify_assertion(&party, &third, &used, &registered.public_key, 5, true).unwrap().clone_warning);
}

#[test]
fn what_is_not_for_this_site_or_this_challenge_is_refused() {
    let party = party();
    let mut authenticator = Authenticator::new();
    let challenge = challenge();
    let made = authenticator.register(&party.id, ORIGIN, &b64(&challenge));
    let registered = verify_registration(&party, &challenge, &made, false).unwrap();
    let refused = |result: Result<Asserted, Refused>| result.unwrap_err().0;
    // Another challenge.
    let other = super::challenge();
    let used = authenticator.assert(&party.id, ORIGIN, &b64(&other), None);
    assert!(
        refused(verify_assertion(&party, &challenge, &used, &registered.public_key, 0, false)).contains("challenge")
    );
    // Another page.
    let fresh = super::challenge();
    let used = authenticator.assert(&party.id, "https://evil.example.test", &b64(&fresh), None);
    assert!(refused(verify_assertion(&party, &fresh, &used, &registered.public_key, 0, false)).contains("origin"));
    // Another site's credential.
    let used = authenticator.assert("other.example.test", ORIGIN, &b64(&fresh), None);
    assert!(
        refused(verify_assertion(&party, &fresh, &used, &registered.public_key, 0, false)).contains("another site")
    );
    // The answer of a registration is no sign-in.
    let mut used = authenticator.assert(&party.id, ORIGIN, &b64(&fresh), None);
    let client = Authenticator::client_data("webauthn.create", &b64(&fresh), ORIGIN);
    used["response"]["clientDataJSON"] = json!(b64(&client));
    assert!(
        refused(verify_assertion(&party, &fresh, &used, &registered.public_key, 0, false)).contains("webauthn.get")
    );
    // A signature changed on the way, or made by another key.
    let mut used = authenticator.assert(&party.id, ORIGIN, &b64(&fresh), None);
    let mut signature = unb64(used["response"]["signature"].as_str().unwrap()).unwrap();
    let last = signature.len() - 1;
    signature[last] ^= 1;
    used["response"]["signature"] = json!(b64(&signature));
    assert!(refused(verify_assertion(&party, &fresh, &used, &registered.public_key, 0, false)).contains("signature"));
    let stranger = Authenticator::new();
    let used = authenticator.assert(&party.id, ORIGIN, &b64(&fresh), None);
    assert!(refused(verify_assertion(&party, &fresh, &used, &stranger.cose_key(), 0, false)).contains("signature"));
    // A person who was not verified, when verification is required.
    authenticator.verifies = false;
    let used = authenticator.assert(&party.id, ORIGIN, &b64(&fresh), None);
    assert!(refused(verify_assertion(&party, &fresh, &used, &registered.public_key, 0, true)).contains("verified"));
    // A registration whose id is not the attested one.
    let mut made = Authenticator::new().register(&party.id, ORIGIN, &b64(&challenge));
    made["rawId"] = json!(b64(b"another id"));
    assert!(verify_registration(&party, &challenge, &made, false).unwrap_err().0.contains("attested"));
}

#[test]
fn a_packed_attestation_is_checked_with_its_key() {
    let party = party();
    let authenticator = Authenticator::new();
    let challenge = challenge();
    let client = Authenticator::client_data("webauthn.create", &b64(&challenge), ORIGIN);
    let data = authenticator.data(&party.id, true);
    let mut signed = data.clone();
    signed.extend_from_slice(&sha2::Sha256::digest(&client));
    let object = |signature: Vec<u8>| {
        cbor::encode(&Cbor::Map(vec![
            (Cbor::Text("fmt".to_owned()), Cbor::Text("packed".to_owned())),
            (
                Cbor::Text("attStmt".to_owned()),
                Cbor::Map(vec![
                    (Cbor::Text("alg".to_owned()), Cbor::Integer(-7)),
                    (Cbor::Text("sig".to_owned()), Cbor::Bytes(signature)),
                ]),
            ),
            (Cbor::Text("authData".to_owned()), Cbor::Bytes(data.clone())),
        ]))
    };
    let answer = |signature: Vec<u8>| {
        json!({ "id": b64(&authenticator.credential_id), "type": "public-key",
                "response": { "clientDataJSON": b64(&client), "attestationObject": b64(&object(signature)) } })
    };
    let good = verify_registration(&party, &challenge, &answer(authenticator.sign(&signed)), true).unwrap();
    assert_eq!(good.attestation_type, "packed");
    let bad = verify_registration(&party, &challenge, &answer(authenticator.sign(b"something else")), true);
    assert!(bad.unwrap_err().0.contains("attestation signature"));
}

#[test]
fn keys_of_edwards_and_rsa_sign_in_too() {
    use ring::signature::KeyPair as _;
    let rng = ring::rand::SystemRandom::new();
    let document = ring::signature::Ed25519KeyPair::generate_pkcs8(&rng).unwrap();
    let ed = ring::signature::Ed25519KeyPair::from_pkcs8(document.as_ref()).unwrap();
    let key = cbor::encode(&Cbor::Map(vec![
        (Cbor::Integer(1), Cbor::Integer(1)),
        (Cbor::Integer(3), Cbor::Integer(-8)),
        (Cbor::Integer(-1), Cbor::Integer(6)),
        (Cbor::Integer(-2), Cbor::Bytes(ed.public_key().as_ref().to_vec())),
    ]));
    assert_eq!(cose_verifies(&key, b"message", ed.sign(b"message").as_ref()), Ok(true));
    assert_eq!(cose_verifies(&key, b"other", ed.sign(b"message").as_ref()), Ok(false));
    let pair = crate::oidc::tests::rsa_pair();
    let public: ring::signature::RsaPublicKeyComponents<Vec<u8>> = pair.public().into();
    let key = cbor::encode(&Cbor::Map(vec![
        (Cbor::Integer(1), Cbor::Integer(3)),
        (Cbor::Integer(3), Cbor::Integer(-257)),
        (Cbor::Integer(-1), Cbor::Bytes(public.n.clone())),
        (Cbor::Integer(-2), Cbor::Bytes(public.e)),
    ]));
    let mut signature = vec![0_u8; pair.public().modulus_len()];
    pair.sign(&ring::signature::RSA_PKCS1_SHA256, &rng, b"message", &mut signature).unwrap();
    assert_eq!(cose_verifies(&key, b"message", &signature), Ok(true));
    // A key of an algorithm nobody checks.
    let unknown =
        cbor::encode(&Cbor::Map(vec![(Cbor::Integer(1), Cbor::Integer(2)), (Cbor::Integer(3), Cbor::Integer(-47))]));
    assert!(cose_verifies(&unknown, b"m", b"s").is_err());
}

#[test]
fn the_options_are_the_json_the_browser_reads() {
    let party = party();
    let options = creation_options(
        &party,
        (b"user-1", "ann@example.test", "Ann"),
        &[1, 2, 3],
        &[Named { id: vec![9, 9], transports: vec!["usb".to_owned()] }],
        json!({ "authenticatorSelection": { "residentKey": "required" }, "attestation": "none" }),
    );
    assert_eq!(options["rp"], json!({ "name": "App", "id": "app.example.test" }));
    assert_eq!(options["user"]["id"], json!(base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(b"user-1")));
    assert_eq!(options["challenge"], json!("AQID"));
    assert_eq!(options["pubKeyCredParams"][0], json!({ "type": "public-key", "alg": -7 }));
    assert_eq!(options["excludeCredentials"], json!([{ "type": "public-key", "id": "CQk", "transports": ["usb"] }]));
    assert_eq!(options["authenticatorSelection"], json!({ "residentKey": "required" }));
    assert_eq!(options["attestation"], json!("none"));
    let request = request_options(&party, &[1, 2, 3], &[], Some("preferred"));
    assert_eq!(
        request,
        json!({ "challenge": "AQID", "timeout": 300_000, "rpId": "app.example.test", "userVerification": "preferred" })
    );
}
