//! OpenID Connect, as a relying party : the discovery document an issuer publishes, its keys, and the checks of an ID
//! token (its signature, its issuer, its audience, its times, `at_hash`).
//!
//! Generic : Supabase's Auth uses it for `signInWithIdToken` and for the providers whose callback brings an ID token ;
//! anything else of API Maker which takes ID tokens can. The documents and the keys are kept an hour (or as long as
//! the answer allows) ; a token whose key is not among the ones kept reads the keys again once, for an issuer which
//! rotated its keys since.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use parking_lot::Mutex;
use serde_json::{Map, Value};

/// How long a document or a set of keys is kept.
const KEEP: Duration = Duration::from_secs(60 * 60);
/// How long reading one may take.
const PATIENCE: Duration = Duration::from_secs(15);
/// How far the clock of an issuer may be ahead, for a token which is not good yet (`nbf`).
const AHEAD: i64 = 5 * 60;
/// A set of keys is read again for an unknown key id no more often than this.
const REREAD_AFTER: Duration = Duration::from_secs(60);
/// The most documents, and sets of keys, kept.
const MOST_KEPT: usize = 64;
/// The most bytes of a document or a set of keys.
const MOST_BYTES: usize = 1024 * 1024;

/// What an issuer publishes at `/.well-known/openid-configuration`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Discovery {
    /// `issuer`.
    pub issuer: String,
    /// `authorization_endpoint`.
    pub authorization_endpoint: Option<String>,
    /// `token_endpoint`.
    pub token_endpoint: Option<String>,
    /// `userinfo_endpoint`.
    pub userinfo_endpoint: Option<String>,
    /// `jwks_uri`.
    pub jwks_uri: String,
    /// `id_token_signing_alg_values_supported` : what its tokens are signed with ; none said : `RS256`.
    pub algorithms: Vec<String>,
    /// The whole document.
    pub document: Map<String, Value>,
}

impl Discovery {
    /// Of a document.
    ///
    /// # Errors
    ///
    /// One which says no keys.
    fn of(document: Map<String, Value>, url: &str) -> Result<Self, String> {
        let text = |name: &str| document.get(name).and_then(Value::as_str).map(str::to_owned);
        let algorithms = document.get("id_token_signing_alg_values_supported").and_then(Value::as_array);
        Ok(Self {
            issuer: text("issuer").unwrap_or_default(),
            authorization_endpoint: text("authorization_endpoint"),
            token_endpoint: text("token_endpoint"),
            userinfo_endpoint: text("userinfo_endpoint"),
            jwks_uri: text("jwks_uri").ok_or_else(|| format!("{url}: no jwks_uri"))?,
            algorithms: algorithms.into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect(),
            document,
        })
    }
}

/// What was read, and until when it is kept.
struct Kept<T> {
    value: Arc<T>,
    until: Instant,
    read_at: Instant,
}

static DISCOVERED: LazyLock<Mutex<HashMap<String, Kept<Discovery>>>> = LazyLock::new(|| Mutex::new(HashMap::new()));
static KEY_SETS: LazyLock<Mutex<HashMap<String, Kept<Vec<Value>>>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

/// Keeps a value under its address, among no more than [`MOST_KEPT`] : the oldest goes first.
fn keep<T>(kept: &mut HashMap<String, Kept<T>>, url: &str, value: Arc<T>, max_age: Option<u64>) {
    if !kept.contains_key(url) && kept.len() >= MOST_KEPT {
        let now = Instant::now();
        kept.retain(|_, found| found.until > now);
        if kept.len() >= MOST_KEPT
            && let Some(oldest) = kept.iter().min_by_key(|(_, found)| found.until).map(|(address, _)| address.clone())
        {
            kept.remove(&oldest);
        }
    }
    let keep_for = max_age.map_or(KEEP, |seconds| Duration::from_secs(seconds.clamp(60, 24 * 60 * 60)));
    let now = Instant::now();
    kept.insert(url.to_owned(), Kept { value, until: now + keep_for, read_at: now });
}

/// A JSON object read from an address.
async fn read_json(url: &str) -> Result<(Map<String, Value>, Option<u64>), String> {
    let fetched = crate::fetch::get(url, PATIENCE).await.map_err(|error| format!("{url}: {error}"))?;
    if fetched.status != 200 {
        return Err(format!("{url}: the answer is {}", fetched.status));
    }
    if fetched.body.len() > MOST_BYTES {
        return Err(format!("{url}: the answer is too long"));
    }
    match serde_json::from_slice::<Value>(&fetched.body) {
        Ok(Value::Object(object)) => Ok((object, fetched.max_age)),
        _ => Err(format!("{url}: the answer is no JSON object")),
    }
}

/// Two issuers are the same : the same text, a slash at the end aside.
#[must_use]
pub fn same_issuer(one: &str, other: &str) -> bool {
    one.trim_end_matches('/') == other.trim_end_matches('/')
}

/// The discovery document of an issuer, kept.
///
/// # Errors
///
/// When it could not be read, or names another issuer.
pub async fn discover(issuer: &str) -> Result<Arc<Discovery>, String> {
    let url = format!("{}/.well-known/openid-configuration", issuer.trim_end_matches('/'));
    if let Some(found) = DISCOVERED.lock().get(&url).filter(|found| found.until > Instant::now()) {
        return Ok(Arc::clone(&found.value));
    }
    let (document, max_age) = read_json(&url).await?;
    let discovery = Discovery::of(document, &url)?;
    let said = &discovery.issuer;
    if !same_issuer(said, issuer) {
        return Err(format!(
            "the issuer did not match the issuer returned by the provider, expected \"{issuer}\" got \"{said}\""
        ));
    }
    let discovery = Arc::new(discovery);
    keep(&mut DISCOVERED.lock(), &url, Arc::clone(&discovery), max_age);
    Ok(discovery)
}

/// The discovery document at an address somebody gave through an API, kept : it is read at a public address alone, and must
/// name `issuer` letter by letter. `again` : read now, whatever is kept.
///
/// # Errors
///
/// In GoTrue's words : what it could not be read for, or what it lacks.
pub async fn discover_at(issuer: &str, url: &str, again: bool) -> Result<Arc<Discovery>, String> {
    let kept = |found: &&Kept<Discovery>| found.until > Instant::now() && found.value.issuer == issuer;
    if !again && let Some(found) = DISCOVERED.lock().get(url).filter(kept) {
        return Ok(Arc::clone(&found.value));
    }
    let asked = crate::fetch::Asked {
        method: "GET".to_owned(),
        url: url.to_owned(),
        headers: vec![("accept".to_owned(), "application/json".to_owned())],
        body: Vec::new(),
    };
    let answered = crate::fetch::request_public(asked, PATIENCE, MOST_BYTES)
        .await
        .map_err(|error| format!("oidc: discovery request to {url} failed: {error}"))?;
    if answered.status != 200 {
        let status = format!("{} {}", answered.status, answered.status_text);
        return Err(format!("oidc: discovery request to {url} returned {}", status.trim_end()));
    }
    let document: Map<String, Value> = serde_json::from_slice(&answered.body)
        .map_err(|error| format!("oidc: failed to decode discovery document from {url}: {error}"))?;
    let discovery = Discovery::of(document, url);
    let said = discovery.as_ref().map_or("", |discovery| &discovery.issuer);
    if discovery.is_ok() && said != issuer {
        return Err(format!("oidc: issuer mismatch, expected {issuer:?} got {said:?}"));
    }
    let discovery = Arc::new(discovery?);
    keep(&mut DISCOVERED.lock(), url, Arc::clone(&discovery), None);
    Ok(discovery)
}

/// The keys at an address (`jwks_uri`), kept ; `again` reads them again unless they were read a moment ago.
///
/// # Errors
///
/// When they could not be read.
pub async fn keys(jwks_uri: &str, again: bool) -> Result<Arc<Vec<Value>>, String> {
    if let Some(found) = KEY_SETS
        .lock()
        .get(jwks_uri)
        .filter(|found| found.until > Instant::now() && (!again || found.read_at.elapsed() < REREAD_AFTER))
    {
        return Ok(Arc::clone(&found.value));
    }
    let (set, max_age) = read_json(jwks_uri).await?;
    let Some(Value::Array(listed)) = set.get("keys") else { return Err(format!("{jwks_uri}: no keys")) };
    let listed = Arc::new(listed.clone());
    keep(&mut KEY_SETS.lock(), jwks_uri, Arc::clone(&listed), max_age);
    Ok(listed)
}

/// What a token is checked against, besides its signature.
#[derive(Debug, Clone, Default)]
pub struct Checks {
    /// `iss` must be one of these (a slash at the end aside) ; none : not checked.
    pub issuers: Vec<String>,
    /// `aud` (or one of them) must be one of these ; none : not checked.
    pub audiences: Vec<String>,
    /// The access token which came with it : the token's `at_hash`, when it has one, must be of it.
    pub access_token: Option<String>,
    /// Now, in seconds.
    pub now: i64,
}

/// Why an ID token was not taken.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Refused {
    /// Not three parts of Base64 with JSON in them.
    #[error("the token is malformed")]
    Malformed,
    /// An algorithm this module does not check (`none`, a secret's).
    #[error("the algorithm {0} is not supported")]
    Algorithm(String),
    /// No key of the issuer has the token's id.
    #[error("no key of the issuer has the id {0}")]
    NoKey(String),
    /// The keys could not be read.
    #[error("the keys could not be read: {0}")]
    Keys(String),
    /// The signature is not the one of the key.
    #[error("the signature is invalid")]
    Signature,
    /// Another issuer.
    #[error("the issuer {0} is not expected")]
    Issuer(String),
    /// Another audience.
    #[error("the audience {0} is not expected")]
    Audience(String),
    /// `exp` is past, or not said.
    #[error("the token is expired")]
    Expired,
    /// `nbf` (or `iat`) is to come.
    #[error("the token is not valid yet")]
    NotYet,
    /// `at_hash` is of another access token.
    #[error("the token is of another access token")]
    AccessToken,
}

/// The parts of a token : its header, its claims, what is signed, the signature.
type Parts<'a> = (Map<String, Value>, Map<String, Value>, &'a str, Vec<u8>);

fn parts(token: &str) -> Result<Parts<'_>, Refused> {
    let (header, claims) = am_crypto::jws::read_unchecked(token).ok_or(Refused::Malformed)?;
    let (signed, signature) = token.rsplit_once('.').ok_or(Refused::Malformed)?;
    let signature = URL_SAFE_NO_PAD.decode(signature.trim_end_matches('=')).map_err(|_| Refused::Malformed)?;
    Ok((header, claims, signed, signature))
}

/// Bytes of a member of a key in Base64 (URL-safe, padding or not).
fn bytes_of(key: &Value, name: &str) -> Option<Vec<u8>> {
    URL_SAFE_NO_PAD.decode(key.get(name)?.as_str()?.trim_end_matches('=')).ok()
}

/// Whether a key of a set (a JWK) signed `signed` with `algorithm`.
#[must_use]
pub fn key_verifies(key: &Value, algorithm: &str, signed: &[u8], signature: &[u8]) -> bool {
    use ring::signature::{ECDSA_P256_SHA256_FIXED, ECDSA_P384_SHA384_FIXED, ED25519, UnparsedPublicKey};
    let kind = key.get("kty").and_then(Value::as_str).unwrap_or_default();
    match (kind, algorithm) {
        ("RSA", "RS256" | "RS384" | "RS512" | "PS256" | "PS384" | "PS512") => {
            let (Some(modulus), Some(exponent)) = (bytes_of(key, "n"), bytes_of(key, "e")) else { return false };
            rsa_verifies(&modulus, &exponent, algorithm, signed, signature)
        }
        ("EC", "ES256" | "ES384") => {
            let curve = key.get("crv").and_then(Value::as_str).unwrap_or_default();
            let (Some(x), Some(y)) = (bytes_of(key, "x"), bytes_of(key, "y")) else { return false };
            let mut point = vec![4_u8];
            point.extend_from_slice(&x);
            point.extend_from_slice(&y);
            match (curve, algorithm) {
                ("P-256", "ES256") if x.len() == 32 && y.len() == 32 => {
                    UnparsedPublicKey::new(&ECDSA_P256_SHA256_FIXED, &point).verify(signed, signature).is_ok()
                }
                ("P-384", "ES384") if x.len() == 48 && y.len() == 48 => {
                    UnparsedPublicKey::new(&ECDSA_P384_SHA384_FIXED, &point).verify(signed, signature).is_ok()
                }
                _ => false,
            }
        }
        ("OKP", "EdDSA" | "Ed25519") => {
            let curve = key.get("crv").and_then(Value::as_str).unwrap_or_default();
            let Some(x) = bytes_of(key, "x") else { return false };
            curve == "Ed25519" && UnparsedPublicKey::new(&ED25519, &x).verify(signed, signature).is_ok()
        }
        _ => false,
    }
}

/// Whether a public key of RSA (its modulus and exponent, big-endian) signed `signed` with `algorithm` (`RS256`…,
/// `PS256`…).
#[must_use]
pub fn rsa_verifies(modulus: &[u8], exponent: &[u8], algorithm: &str, signed: &[u8], signature: &[u8]) -> bool {
    use ring::signature::{
        RSA_PKCS1_2048_8192_SHA256, RSA_PKCS1_2048_8192_SHA384, RSA_PKCS1_2048_8192_SHA512, RSA_PSS_2048_8192_SHA256,
        RSA_PSS_2048_8192_SHA384, RSA_PSS_2048_8192_SHA512, RsaPublicKeyComponents,
    };
    let parameters = match algorithm {
        "RS256" => &RSA_PKCS1_2048_8192_SHA256,
        "RS384" => &RSA_PKCS1_2048_8192_SHA384,
        "RS512" => &RSA_PKCS1_2048_8192_SHA512,
        "PS256" => &RSA_PSS_2048_8192_SHA256,
        "PS384" => &RSA_PSS_2048_8192_SHA384,
        "PS512" => &RSA_PSS_2048_8192_SHA512,
        _ => return false,
    };
    RsaPublicKeyComponents { n: modulus, e: exponent }.verify(parameters, signed, signature).is_ok()
}

/// The keys of a set which may have signed a token : the one of its `kid`, or every key when it names none.
fn candidates<'a>(set: &'a [Value], kid: Option<&str>) -> Vec<&'a Value> {
    set.iter()
        .filter(|key| key.get("use").and_then(Value::as_str).is_none_or(|purpose| purpose == "sig"))
        .filter(|key| kid.is_none_or(|kid| key.get("kid").and_then(Value::as_str) == Some(kid)))
        .collect()
}

/// Checks the signature of a token with the keys at `jwks_uri` : the keys are read again once when none of the kept ones
/// signed it.
///
/// # Errors
///
/// [`Refused`] says why.
pub async fn verify_signature(token: &str, jwks_uri: &str) -> Result<Map<String, Value>, Refused> {
    let (header, claims, signed, signature) = parts(token)?;
    let algorithm = header.get("alg").and_then(Value::as_str).unwrap_or_default().to_owned();
    if !matches!(
        algorithm.as_str(),
        "RS256" | "RS384" | "RS512" | "PS256" | "PS384" | "PS512" | "ES256" | "ES384" | "EdDSA"
    ) {
        return Err(Refused::Algorithm(algorithm));
    }
    let kid = header.get("kid").and_then(Value::as_str).map(str::to_owned);
    for again in [false, true] {
        let set = keys(jwks_uri, again).await.map_err(Refused::Keys)?;
        let found = candidates(&set, kid.as_deref());
        if found.is_empty() {
            continue;
        }
        if found.iter().any(|key| key_verifies(key, &algorithm, signed.as_bytes(), &signature)) {
            return Ok(claims);
        }
        // (An issuer may have another key under the same id since.)
        if again {
            return Err(Refused::Signature);
        }
    }
    Err(Refused::NoKey(kid.unwrap_or_default()))
}

/// The claims of a token checked against `checks` (its signature apart).
///
/// # Errors
///
/// [`Refused`] says why.
pub fn check_claims(claims: &Map<String, Value>, checks: &Checks) -> Result<(), Refused> {
    let issuer = claims.get("iss").and_then(Value::as_str).unwrap_or_default();
    if !checks.issuers.is_empty() && !checks.issuers.iter().any(|expected| same_issuer(expected, issuer)) {
        return Err(Refused::Issuer(issuer.to_owned()));
    }
    let audiences = audiences_of(claims);
    if !checks.audiences.is_empty() && !audiences.iter().any(|audience| checks.audiences.contains(audience)) {
        return Err(Refused::Audience(audiences.join(", ")));
    }
    let number = |name: &str| claims.get(name).and_then(Value::as_f64);
    // An ID token says when it ends (OpenID Connect Core 2).
    if number("exp").is_none_or(|expires| expires <= checks.now as f64) {
        return Err(Refused::Expired);
    }
    if number("nbf").is_some_and(|not_before| not_before > (checks.now + AHEAD) as f64) {
        return Err(Refused::NotYet);
    }
    Ok(())
}

/// The audiences of a token : `aud` as a text or a list.
#[must_use]
pub fn audiences_of(claims: &Map<String, Value>) -> Vec<String> {
    match claims.get("aud") {
        Some(Value::String(one)) => vec![one.clone()],
        Some(Value::Array(many)) => many.iter().filter_map(Value::as_str).map(str::to_owned).collect(),
        _ => Vec::new(),
    }
}

/// Checks an ID token of an issuer : what it is signed with, its claims, its signature with the issuer's keys, and that the
/// access token beside it is its own.
///
/// # Errors
///
/// [`Refused`] says why.
pub async fn verify(token: &str, discovery: &Discovery, checks: &Checks) -> Result<Map<String, Value>, Refused> {
    let (header, claims) = am_crypto::jws::read_unchecked(token).ok_or(Refused::Malformed)?;
    let algorithm = header.get("alg").and_then(Value::as_str).unwrap_or_default();
    let is_its = if discovery.algorithms.is_empty() {
        algorithm == "RS256"
    } else {
        discovery.algorithms.iter().any(|known| known == algorithm)
    };
    if !is_its {
        return Err(Refused::Algorithm(algorithm.to_owned()));
    }
    check_claims(&claims, checks)?;
    let claims = verify_signature(token, &discovery.jwks_uri).await?;
    let hash = claims.get("at_hash").and_then(Value::as_str).filter(|hash| !hash.is_empty());
    if let (Some(access), Some(hash)) = (&checks.access_token, hash)
        && !access_token_matches(algorithm, access, hash)
    {
        return Err(Refused::AccessToken);
    }
    Ok(claims)
}

/// Whether `at_hash` is the one of an access token : the left half of its hash by the hash of the token's algorithm,
/// in Base64 (OpenID Connect Core 3.1.3.6).
#[must_use]
pub fn access_token_matches(algorithm: &str, access_token: &str, at_hash: &str) -> bool {
    use sha2::Digest as _;
    let digest = match algorithm {
        "RS384" | "PS384" | "ES384" => sha2::Sha384::digest(access_token.as_bytes()).to_vec(),
        "RS512" | "PS512" | "EdDSA" => sha2::Sha512::digest(access_token.as_bytes()).to_vec(),
        _ => sha2::Sha256::digest(access_token.as_bytes()).to_vec(),
    };
    let half = &digest[..digest.len() / 2];
    am_crypto::hash::same_secret(URL_SAFE_NO_PAD.encode(half).as_bytes(), at_hash.trim_end_matches('=').as_bytes())
}

/// Forgets what was kept of the addresses which begin with `prefix` : a provider which was changed (and the tests, each with
/// its own server).
pub(crate) fn forget(prefix: &str) {
    DISCOVERED.lock().retain(|url, _| !url.starts_with(prefix));
    KEY_SETS.lock().retain(|url, _| !url.starts_with(prefix));
}

#[cfg(test)]
#[path = "oidc_tests.rs"]
pub(crate) mod tests;
