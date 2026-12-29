//! WebAuthn (Level 3), as a relying party : the options a page gives `navigator.credentials.create()` and `.get()`, and
//! the checks of what the authenticator answered (its client data, its authenticator data, its signature).
//!
//! Generic : Supabase's Auth uses it for passkeys and WebAuthn factors ; any sign-in of API Maker can. The credentials
//! are kept as authenticators write them : their id, and their public key in COSE (ES256, ES384, EdDSA, RS256…,
//! PS256…). Attestation is not asked for (`attestation: "none"`) : a `packed` statement is checked with the key it
//! names, the others are taken as they come, as nobody asked for them.

pub mod cbor;

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde_json::{Value, json};
use sha2::Digest as _;

use cbor::Cbor;

/// How long a ceremony may take, in milliseconds.
pub const TIMEOUT_MS: u64 = 300_000;

/// The algorithms of the keys this module checks (COSE), in the order a page lists them. (Supabase Auth lists one more, ES512
/// after ES384 : no authenticator makes such a key when it can make one of ES256.)
pub const ALGORITHMS: [i64; 9] = [-7, -35, -257, -258, -259, -37, -38, -39, -8];

/// Who the credentials are for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RelyingParty {
    /// The domain credentials are bound to (`rp.id`).
    pub id: String,
    /// The name a person sees.
    pub name: String,
    /// The pages which may use them (`https://app.example.com`).
    pub origins: Vec<String>,
}

/// A credential an authenticator made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Registered {
    /// Its id.
    pub credential_id: Vec<u8>,
    /// Its public key, in COSE.
    pub public_key: Vec<u8>,
    /// Its counter of signatures.
    pub sign_count: u32,
    /// The model of the authenticator.
    pub aaguid: [u8; 16],
    /// The format of the attestation (`none`, `packed`…).
    pub attestation_type: String,
    /// It may be backed up (synced passkeys).
    pub backup_eligible: bool,
    /// It is backed up.
    pub backed_up: bool,
    /// How it is reached (`internal`, `hybrid`, `usb`…).
    pub transports: Vec<String>,
    /// The person was verified (a PIN, a face, a finger).
    pub user_verified: bool,
}

/// What a sign-in with a credential says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asserted {
    /// The counter of signatures now.
    pub sign_count: u32,
    /// It is backed up now.
    pub backed_up: bool,
    /// The person the authenticator says it is for (`userHandle`).
    pub user_handle: Option<Vec<u8>>,
    /// The person was verified.
    pub user_verified: bool,
    /// The counter did not go up : the credential may have been copied.
    pub clone_warning: bool,
}

/// Why an answer of an authenticator was refused.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct Refused(pub String);

fn refused(message: impl Into<String>) -> Refused {
    Refused(message.into())
}

/// A challenge : 32 random bytes.
#[must_use]
pub fn challenge() -> Vec<u8> {
    let mut bytes = vec![0_u8; 32];
    getrandom::fill(&mut bytes).unwrap_or_else(|_| {
        // No randomness from the system : the time and a counter, which still differ for every call.
        let seed = format!("{:?}{}", std::time::SystemTime::now(), uuid::Uuid::new_v4());
        bytes.copy_from_slice(&sha2::Sha256::digest(seed.as_bytes()));
    });
    bytes
}

/// Bytes in unpadded URL-safe Base64, as WebAuthn's JSON writes them.
#[must_use]
pub fn b64(bytes: &[u8]) -> String {
    URL_SAFE_NO_PAD.encode(bytes)
}

/// Bytes of URL-safe Base64, padded or not (standard Base64 is read too).
#[must_use]
pub fn unb64(text: &str) -> Option<Vec<u8>> {
    let text = text.trim_end_matches('=');
    URL_SAFE_NO_PAD.decode(text).ok().or_else(|| base64::engine::general_purpose::STANDARD_NO_PAD.decode(text).ok())
}

/// A credential a page names : its id, how it is reached.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Named {
    /// Its id.
    pub id: Vec<u8>,
    /// Its transports.
    pub transports: Vec<String>,
}

fn descriptors(credentials: &[Named]) -> Vec<Value> {
    credentials
        .iter()
        .map(|credential| {
            let mut descriptor = json!({ "type": "public-key", "id": b64(&credential.id) });
            if !credential.transports.is_empty() {
                descriptor["transports"] = json!(credential.transports);
            }
            descriptor
        })
        .collect()
}

/// The options of `navigator.credentials.create()` (`PublicKeyCredentialCreationOptionsJSON`), for a user : the handle, the name
/// and the name which is shown. `more` is what else the options say (`authenticatorSelection`, `attestation`).
#[must_use]
pub fn creation_options(
    party: &RelyingParty,
    (user_id, user_name, display_name): (&[u8], &str, &str),
    challenge: &[u8],
    exclude: &[Named],
    more: Value,
) -> Value {
    let mut options = json!({
        "rp": { "name": party.name, "id": party.id },
        "user": { "name": user_name, "displayName": display_name, "id": b64(user_id) },
        "challenge": b64(challenge),
        "pubKeyCredParams": ALGORITHMS.iter().map(|alg| json!({ "type": "public-key", "alg": alg })).collect::<Vec<_>>(),
        "timeout": TIMEOUT_MS,
    });
    if !exclude.is_empty() {
        options["excludeCredentials"] = json!(descriptors(exclude));
    }
    if let (Some(options), Value::Object(more)) = (options.as_object_mut(), more) {
        options.extend(more);
    }
    options
}

/// The options of `navigator.credentials.get()` (`PublicKeyCredentialRequestOptionsJSON`) : no credentials named
/// lets the person pick any passkey of the site.
#[must_use]
pub fn request_options(party: &RelyingParty, challenge: &[u8], allow: &[Named], verification: Option<&str>) -> Value {
    let mut options = json!({ "challenge": b64(challenge), "timeout": TIMEOUT_MS, "rpId": party.id });
    if let Some(verification) = verification {
        options["userVerification"] = json!(verification);
    }
    if !allow.is_empty() {
        options["allowCredentials"] = json!(descriptors(allow));
    }
    options
}

/// The client data of a ceremony, checked : its type, its challenge, its origin. Gives its hash.
fn client_data(party: &RelyingParty, encoded: &str, kind: &str, challenge: &[u8]) -> Result<Vec<u8>, Refused> {
    let bytes = unb64(encoded).ok_or_else(|| refused("clientDataJSON is not Base64"))?;
    let data: Value = serde_json::from_slice(&bytes).map_err(|_| refused("clientDataJSON is not JSON"))?;
    if data.get("type").and_then(Value::as_str) != Some(kind) {
        return Err(refused(format!("the client data is not of a {kind} ceremony")));
    }
    let said = data.get("challenge").and_then(Value::as_str).and_then(unb64);
    if !said.is_some_and(|said| am_crypto::hash::same_secret(&said, challenge)) {
        return Err(refused("the challenge is not the one asked"));
    }
    let origin = data.get("origin").and_then(Value::as_str).unwrap_or_default();
    if !party.origins.iter().any(|allowed| allowed.trim_end_matches('/') == origin.trim_end_matches('/')) {
        return Err(refused(format!("the origin {origin} is not one of the site")));
    }
    Ok(sha2::Sha256::digest(&bytes).to_vec())
}

/// The flags of authenticator data.
const USER_PRESENT: u8 = 0x01;
const USER_VERIFIED: u8 = 0x04;
const BACKUP_ELIGIBLE: u8 = 0x08;
const BACKED_UP: u8 = 0x10;
const ATTESTED: u8 = 0x40;

/// Authenticator data, read.
struct AuthenticatorData {
    flags: u8,
    sign_count: u32,
    /// The attested credential : its model, its id, its key (COSE bytes).
    attested: Option<([u8; 16], Vec<u8>, Vec<u8>)>,
}

/// Reads authenticator data and checks its party, its flags.
fn authenticator_data(party: &RelyingParty, bytes: &[u8], verification: bool) -> Result<AuthenticatorData, Refused> {
    if bytes.len() < 37 {
        return Err(refused("the authenticator data is too short"));
    }
    let expected = sha2::Sha256::digest(party.id.as_bytes());
    if bytes[..32] != expected[..] {
        return Err(refused("the authenticator data is of another site"));
    }
    let flags = bytes[32];
    if flags & USER_PRESENT == 0 {
        return Err(refused("the person was not present"));
    }
    if verification && flags & USER_VERIFIED == 0 {
        return Err(refused("the person was not verified"));
    }
    if flags & BACKED_UP != 0 && flags & BACKUP_ELIGIBLE == 0 {
        return Err(refused("a credential which may not be backed up says it is"));
    }
    let sign_count = u32::from_be_bytes([bytes[33], bytes[34], bytes[35], bytes[36]]);
    let attested = if flags & ATTESTED == 0 {
        None
    } else {
        let rest = &bytes[37..];
        if rest.len() < 18 {
            return Err(refused("the attested credential is too short"));
        }
        let mut aaguid = [0_u8; 16];
        aaguid.copy_from_slice(&rest[..16]);
        let id_length = usize::from(u16::from_be_bytes([rest[16], rest[17]]));
        let id = rest.get(18..18 + id_length).ok_or_else(|| refused("the credential id is cut short"))?.to_vec();
        let key_bytes = &rest[18 + id_length..];
        let (_, used) = cbor::decode_prefix(key_bytes).map_err(|error| refused(error.to_string()))?;
        Some((aaguid, id, key_bytes[..used].to_vec()))
    };
    Ok(AuthenticatorData { flags, sign_count, attested })
}

/// Whether a public key in COSE signed `signed` (WebAuthn's ECDSA signatures are DER).
///
/// # Errors
///
/// A key of no kind this module checks.
pub fn cose_verifies(key: &[u8], signed: &[u8], signature: &[u8]) -> Result<bool, Refused> {
    use ring::signature::{ECDSA_P256_SHA256_ASN1, ECDSA_P384_SHA384_ASN1, ED25519, UnparsedPublicKey};
    let key = cbor::decode(key).map_err(|error| refused(error.to_string()))?;
    let kind = key.at(1).and_then(Cbor::integer).ok_or_else(|| refused("the key has no kind"))?;
    let algorithm = key.at(3).and_then(Cbor::integer).ok_or_else(|| refused("the key has no algorithm"))?;
    let bytes = |label: i128| key.at(label).and_then(Cbor::bytes).map(<[u8]>::to_vec);
    match (kind, algorithm) {
        (2, -7 | -35) => {
            let curve = key.at(-1).and_then(Cbor::integer).unwrap_or(0);
            let (Some(x), Some(y)) = (bytes(-2), bytes(-3)) else { return Err(refused("the key has no point")) };
            let mut point = vec![4_u8];
            point.extend_from_slice(&x);
            point.extend_from_slice(&y);
            match (algorithm, curve) {
                (-7, 1) if x.len() == 32 && y.len() == 32 => {
                    Ok(UnparsedPublicKey::new(&ECDSA_P256_SHA256_ASN1, &point).verify(signed, signature).is_ok())
                }
                (-35, 2) if x.len() == 48 && y.len() == 48 => {
                    Ok(UnparsedPublicKey::new(&ECDSA_P384_SHA384_ASN1, &point).verify(signed, signature).is_ok())
                }
                _ => Err(refused("a curve this site does not take")),
            }
        }
        (1, -8) => {
            let curve = key.at(-1).and_then(Cbor::integer).unwrap_or(0);
            let x = bytes(-2).ok_or_else(|| refused("the key has no point"))?;
            if curve != 6 || x.len() != 32 {
                return Err(refused("a curve this site does not take"));
            }
            Ok(UnparsedPublicKey::new(&ED25519, &x).verify(signed, signature).is_ok())
        }
        (3, -257 | -258 | -259 | -37 | -38 | -39) => {
            let (Some(modulus), Some(exponent)) = (bytes(-1), bytes(-2)) else {
                return Err(refused("the key has no modulus"));
            };
            let name = match algorithm {
                -257 => "RS256",
                -258 => "RS384",
                -259 => "RS512",
                -37 => "PS256",
                -38 => "PS384",
                _ => "PS512",
            };
            Ok(crate::oidc::rsa_verifies(&modulus, &exponent, name, signed, signature))
        }
        _ => Err(refused(format!("a key of an algorithm this site does not take ({algorithm})"))),
    }
}

/// Checks the answer of `navigator.credentials.create()` (`RegistrationResponseJSON`) to a challenge : gives the
/// credential to keep.
///
/// # Errors
///
/// [`Refused`] says why.
pub fn verify_registration(
    party: &RelyingParty,
    challenge: &[u8],
    credential: &Value,
    verification: bool,
) -> Result<Registered, Refused> {
    if credential.get("type").and_then(Value::as_str).is_some_and(|kind| kind != "public-key") {
        return Err(refused("not a public key credential"));
    }
    let response = credential.get("response").ok_or_else(|| refused("no response"))?;
    let text = |name: &str| response.get(name).and_then(Value::as_str).unwrap_or_default();
    let client_hash = client_data(party, text("clientDataJSON"), "webauthn.create", challenge)?;
    let attestation_bytes =
        unb64(text("attestationObject")).ok_or_else(|| refused("attestationObject is not Base64"))?;
    let attestation = cbor::decode(&attestation_bytes).map_err(|error| refused(error.to_string()))?;
    let format =
        attestation.named("fmt").and_then(Cbor::text).ok_or_else(|| refused("no attestation format"))?.to_owned();
    let auth_bytes =
        attestation.named("authData").and_then(Cbor::bytes).ok_or_else(|| refused("no authenticator data"))?.to_vec();
    let data = authenticator_data(party, &auth_bytes, verification)?;
    let (aaguid, credential_id, public_key) = data.attested.ok_or_else(|| refused("no credential was attested"))?;
    let statement = attestation.named("attStmt").cloned().unwrap_or(Cbor::Map(Vec::new()));
    match format.as_str() {
        "none" => {
            if !matches!(&statement, Cbor::Map(pairs) if pairs.is_empty()) {
                return Err(refused("an attestation of none says something"));
            }
        }
        "packed" => {
            let signature = statement.named("sig").and_then(Cbor::bytes).ok_or_else(|| refused("no signature"))?;
            let mut signed = auth_bytes;
            signed.extend_from_slice(&client_hash);
            let good = match statement.named("x5c") {
                // Self attestation : signed with the credential itself.
                None => cose_verifies(&public_key, &signed, signature)?,
                Some(Cbor::Array(chain)) => {
                    let leaf = chain.first().and_then(Cbor::bytes).ok_or_else(|| refused("no certificate"))?;
                    certificate_verifies(leaf, &signed, signature)
                }
                Some(_) => false,
            };
            if !good {
                return Err(refused("the attestation signature is invalid"));
            }
        }
        // Nobody asked for an attestation : what the authenticator says of its model is not checked.
        _ => {}
    }
    // The id the page has must be the one of the credential.
    let said_id = credential.get("rawId").or_else(|| credential.get("id")).and_then(Value::as_str).and_then(unb64);
    if said_id.is_some_and(|said| said != credential_id) {
        return Err(refused("the id of the credential is not the attested one"));
    }
    // The key must be of a kind this site checks : a signature of nothing tells.
    cose_verifies(&public_key, b"", b"")?;
    let transports = response
        .get("transports")
        .and_then(Value::as_array)
        .map(|listed| listed.iter().filter_map(Value::as_str).map(str::to_owned).collect())
        .unwrap_or_default();
    Ok(Registered {
        credential_id,
        public_key,
        sign_count: data.sign_count,
        aaguid,
        attestation_type: format,
        backup_eligible: data.flags & BACKUP_ELIGIBLE != 0,
        backed_up: data.flags & BACKED_UP != 0,
        transports,
        user_verified: data.flags & USER_VERIFIED != 0,
    })
}

/// Whether the key of a certificate (DER) signed `signed` : ES256 or RS256, as `packed` attestations sign.
fn certificate_verifies(der: &[u8], signed: &[u8], signature: &[u8]) -> bool {
    use ring::signature::{ECDSA_P256_SHA256_ASN1, UnparsedPublicKey};
    let Ok((_, certificate)) = x509_parser::parse_x509_certificate(der) else { return false };
    let key = certificate.public_key();
    let bits = key.subject_public_key.data.as_ref();
    match key.algorithm.algorithm.to_id_string().as_str() {
        "1.2.840.10045.2.1" => UnparsedPublicKey::new(&ECDSA_P256_SHA256_ASN1, bits).verify(signed, signature).is_ok(),
        "1.2.840.113549.1.1.1" => {
            UnparsedPublicKey::new(&ring::signature::RSA_PKCS1_2048_8192_SHA256, bits).verify(signed, signature).is_ok()
        }
        _ => false,
    }
}

/// Checks the answer of `navigator.credentials.get()` (`AuthenticationResponseJSON`) to a challenge, with the public
/// key kept for its credential and the counter kept.
///
/// # Errors
///
/// [`Refused`] says why.
pub fn verify_assertion(
    party: &RelyingParty,
    challenge: &[u8],
    credential: &Value,
    public_key: &[u8],
    kept_count: u32,
    verification: bool,
) -> Result<Asserted, Refused> {
    let response = credential.get("response").ok_or_else(|| refused("no response"))?;
    let text = |name: &str| response.get(name).and_then(Value::as_str).unwrap_or_default();
    let client_hash = client_data(party, text("clientDataJSON"), "webauthn.get", challenge)?;
    let auth_bytes = unb64(text("authenticatorData")).ok_or_else(|| refused("authenticatorData is not Base64"))?;
    let data = authenticator_data(party, &auth_bytes, verification)?;
    let signature = unb64(text("signature")).ok_or_else(|| refused("signature is not Base64"))?;
    let mut signed = auth_bytes;
    signed.extend_from_slice(&client_hash);
    if !cose_verifies(public_key, &signed, &signature)? {
        return Err(refused("the signature is invalid"));
    }
    let user_handle =
        response.get("userHandle").and_then(Value::as_str).filter(|handle| !handle.is_empty()).and_then(unb64);
    let clone_warning = (data.sign_count > 0 || kept_count > 0) && data.sign_count <= kept_count;
    Ok(Asserted {
        sign_count: data.sign_count,
        backed_up: data.flags & BACKED_UP != 0,
        user_handle,
        user_verified: data.flags & USER_VERIFIED != 0,
        clone_warning,
    })
}

/// Whether something is an answer of an authenticator at all : of `create()` when `made`, else of `get()`. Whether it is true is
/// another question ([`verify_registration`], [`verify_assertion`]).
#[must_use]
pub fn is_answer(credential: &Value, made: bool) -> bool {
    let response = &credential["response"];
    let bytes = |name: &str| response[name].as_str().and_then(unb64).filter(|bytes| !bytes.is_empty());
    let says = bytes("clientDataJSON")
        .is_some_and(|data| serde_json::from_slice::<Value>(&data).is_ok_and(|data| data.is_object()));
    let holds = if made {
        bytes("attestationObject").is_some_and(|object| cbor::decode(&object).is_ok())
    } else {
        bytes("authenticatorData").is_some() && bytes("signature").is_some()
    };
    let named = credential["id"].as_str().is_some_and(|id| !id.is_empty()) && credential_id_of(credential).is_some();
    named && credential["type"] == "public-key" && says && holds
}

/// The id of the credential an answer is of.
#[must_use]
pub fn credential_id_of(credential: &Value) -> Option<Vec<u8>> {
    credential.get("rawId").or_else(|| credential.get("id")).and_then(Value::as_str).and_then(unb64)
}

#[cfg(test)]
pub(crate) mod testing;

#[cfg(test)]
mod tests;
