//! An authenticator of the tests : it makes credentials and signs with them as a security key or a phone does, and
//! answers as a browser serializes what `navigator.credentials` gave.

use ring::rand::SystemRandom;
use ring::signature::{ECDSA_P256_SHA256_ASN1_SIGNING, EcdsaKeyPair, KeyPair as _};
use serde_json::{Value, json};
use sha2::Digest as _;

use super::b64;
use super::cbor::{self, Cbor};

/// An authenticator with one credential of P-256.
pub(crate) struct Authenticator {
    pair: EcdsaKeyPair,
    /// The id of its credential.
    pub credential_id: Vec<u8>,
    /// Its counter of signatures.
    pub count: u32,
    /// Its credential is a synced passkey.
    pub synced: bool,
    /// The person is verified (a PIN, a face).
    pub verifies: bool,
}

impl Authenticator {
    /// A new authenticator, with a credential of 16 random bytes.
    pub(crate) fn new() -> Self {
        let rng = SystemRandom::new();
        let document = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, &rng).expect("a key");
        let pair = EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, document.as_ref(), &rng).expect("read");
        Self { pair, credential_id: super::challenge()[..16].to_vec(), count: 0, synced: true, verifies: true }
    }

    /// Its public key in COSE (ES256).
    pub(crate) fn cose_key(&self) -> Vec<u8> {
        let point = self.pair.public_key().as_ref();
        cbor::encode(&Cbor::Map(vec![
            (Cbor::Integer(1), Cbor::Integer(2)),
            (Cbor::Integer(3), Cbor::Integer(-7)),
            (Cbor::Integer(-1), Cbor::Integer(1)),
            (Cbor::Integer(-2), Cbor::Bytes(point[1..33].to_vec())),
            (Cbor::Integer(-3), Cbor::Bytes(point[33..65].to_vec())),
        ]))
    }

    fn flags(&self, attested: bool) -> u8 {
        let mut flags = 0x01;
        if self.verifies {
            flags |= 0x04;
        }
        if self.synced {
            flags |= 0x08 | 0x10;
        }
        if attested {
            flags |= 0x40;
        }
        flags
    }

    /// Authenticator data for a site.
    pub(crate) fn data(&self, rp_id: &str, attested: bool) -> Vec<u8> {
        let mut data = sha2::Sha256::digest(rp_id.as_bytes()).to_vec();
        data.push(self.flags(attested));
        data.extend_from_slice(&self.count.to_be_bytes());
        if attested {
            data.extend_from_slice(&[0xad; 16]);
            data.extend_from_slice(&u16::try_from(self.credential_id.len()).unwrap_or(0).to_be_bytes());
            data.extend_from_slice(&self.credential_id);
            data.extend_from_slice(&self.cose_key());
        }
        data
    }

    /// The client data a browser writes.
    pub(crate) fn client_data(kind: &str, challenge: &str, origin: &str) -> Vec<u8> {
        json!({ "type": kind, "challenge": challenge, "origin": origin, "crossOrigin": false }).to_string().into_bytes()
    }

    /// Signs with its credential.
    pub(crate) fn sign(&self, message: &[u8]) -> Vec<u8> {
        self.pair.sign(&SystemRandom::new(), message).expect("signed").as_ref().to_vec()
    }

    /// What `navigator.credentials.create()` gives for options (`challenge` as the options say it), serialized.
    pub(crate) fn register(&mut self, rp_id: &str, origin: &str, challenge: &str) -> Value {
        let client = Self::client_data("webauthn.create", challenge, origin);
        let attestation = cbor::encode(&Cbor::Map(vec![
            (Cbor::Text("fmt".to_owned()), Cbor::Text("none".to_owned())),
            (Cbor::Text("attStmt".to_owned()), Cbor::Map(Vec::new())),
            (Cbor::Text("authData".to_owned()), Cbor::Bytes(self.data(rp_id, true))),
        ]));
        json!({
            "id": b64(&self.credential_id),
            "rawId": b64(&self.credential_id),
            "type": "public-key",
            "response": {
                "clientDataJSON": b64(&client),
                "attestationObject": b64(&attestation),
                "transports": ["internal", "hybrid"],
            },
            "clientExtensionResults": {},
            "authenticatorAttachment": "platform",
        })
    }

    /// What `navigator.credentials.get()` gives, serialized : the counter goes up.
    pub(crate) fn assert(&mut self, rp_id: &str, origin: &str, challenge: &str, user_handle: Option<&[u8]>) -> Value {
        self.count += 1;
        let client = Self::client_data("webauthn.get", challenge, origin);
        let data = self.data(rp_id, false);
        let mut signed = data.clone();
        signed.extend_from_slice(&sha2::Sha256::digest(&client));
        let mut response = json!({
            "clientDataJSON": b64(&client),
            "authenticatorData": b64(&data),
            "signature": b64(&self.sign(&signed)),
        });
        if let Some(handle) = user_handle {
            response["userHandle"] = json!(b64(handle));
        }
        json!({
            "id": b64(&self.credential_id),
            "rawId": b64(&self.credential_id),
            "type": "public-key",
            "response": response,
            "clientExtensionResults": {},
        })
    }
}
