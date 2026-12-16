//! JSON Web Tokens, signed and verified the way the `jsonwebtoken` package (9.x) does it.
//!
//! Clients hold tokens the Node.js backend signed, and tokens signed here are checked by Node.js sandboxes and by
//! other servers of the same installation. So the claims, their order, the checks and the order of the checks are
//! the ones of that package. Tokens are signed with HMAC (HS256, HS384, HS512), the algorithms a text secret allows.
//! Tokens of others (AWS Cognito, Google, Azure AD) are verified with the public keys of RSA their issuers publish
//! ([`verify_rsa`]).

use std::sync::OnceLock;

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use hmac::{Hmac, KeyInit as _, Mac as _};
use serde_json::{Map, Value};
use sha2::{Sha256, Sha384, Sha512};
use subtle::ConstantTimeEq as _;

/// A signing algorithm.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Algorithm {
    /// HMAC with SHA-256.
    #[default]
    Hs256,
    /// HMAC with SHA-384.
    Hs384,
    /// HMAC with SHA-512.
    Hs512,
}

impl Algorithm {
    /// Every algorithm a text secret can verify.
    pub const ALL: [Self; 3] = [Self::Hs256, Self::Hs384, Self::Hs512];

    /// The name in the header of a token : `HS256`.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Hs256 => "HS256",
            Self::Hs384 => "HS384",
            Self::Hs512 => "HS512",
        }
    }

    /// The algorithm of a name as it is written in a header. Names are case sensitive.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|algorithm| algorithm.name() == name)
    }

    /// The signature of `input`, as unpadded URL-safe Base64.
    fn signature(self, secret: &[u8], input: &[u8]) -> String {
        // HMAC takes keys of any length, so the keyed constructors never fail.
        let mac = match self {
            Self::Hs256 => Hmac::<Sha256>::new_from_slice(secret).map(|mut mac| {
                mac.update(input);
                mac.finalize().into_bytes().to_vec()
            }),
            Self::Hs384 => Hmac::<Sha384>::new_from_slice(secret).map(|mut mac| {
                mac.update(input);
                mac.finalize().into_bytes().to_vec()
            }),
            Self::Hs512 => Hmac::<Sha512>::new_from_slice(secret).map(|mut mac| {
                mac.update(input);
                mac.finalize().into_bytes().to_vec()
            }),
        };
        URL_SAFE_NO_PAD.encode(mac.unwrap_or_default())
    }
}

/// What a token is signed with, besides its payload. All times are in seconds.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SignOptions {
    /// Signing algorithm.
    pub algorithm: Algorithm,
    /// Lifetime : `exp` becomes the issue time plus this.
    pub expires_in: Option<f64>,
    /// Delay before the token is valid : `nbf` becomes the issue time plus this.
    pub not_before: Option<f64>,
    /// The `aud` claim.
    pub audience: Option<Value>,
    /// The `iss` claim.
    pub issuer: Option<String>,
    /// The `sub` claim.
    pub subject: Option<String>,
    /// The `jti` claim.
    pub jwtid: Option<String>,
    /// The `kid` of the header.
    pub keyid: Option<String>,
    /// Leaves `iat` out.
    pub no_timestamp: bool,
}

/// The claims [`sign`] writes itself, from the moment of signing and from its options. The payload of a token which
/// is signed again (a refresh token turned into new tokens) goes without them : a time of the old token would be
/// the time of the new one, and a claim an option sets is refused in a payload ([`SignError::ClaimAlreadyInPayload`]),
/// so a token signed with an audience or a subject could never be renewed.
pub const WRITTEN_BY_SIGN: [&str; 7] = ["iat", "exp", "nbf", "iss", "jti", "aud", "sub"];

/// Why a token could not be signed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SignError {
    /// No secret was given.
    #[error("secretOrPrivateKey must have a value")]
    MissingSecret,
    /// `iat`, `exp` or `nbf` of the payload is not a number.
    #[error("\"{0}\" should be a number of seconds")]
    ClaimNotANumber(&'static str),
    /// An option would set a claim the payload already has.
    #[error("Bad \"options.{option}\" option. The payload already has an \"{claim}\" property.")]
    ClaimAlreadyInPayload {
        /// The option.
        option: &'static str,
        /// The claim it sets.
        claim: &'static str,
    },
    /// `expiresIn` or `notBefore` would set a time the payload already has : said in other words than for the
    /// other claims.
    #[error("Bad \"options.{option}\" option the payload already has an \"{claim}\" property.")]
    TimeAlreadyInPayload {
        /// The option.
        option: &'static str,
        /// The claim it sets.
        claim: &'static str,
    },
    /// `expiresIn` or `notBefore` is no whole number of seconds.
    #[error("\"{0}\" should be a number of seconds or string representing a timespan")]
    NotASpan(&'static str),
}

/// Signs `payload`.
///
/// The claims are added after the fields of the payload, in this order : `iat` (the payload's own, else `now`),
/// `nbf`, `exp`, `aud`, `iss`, `sub`, `jti`.
///
/// # Errors
///
/// When the secret is empty, when a time claim of the payload is not a number, and when an option would set a claim
/// the payload already has.
pub fn sign(payload: &Map<String, Value>, secret: &[u8], options: &SignOptions, now: i64) -> Result<String, SignError> {
    if secret.is_empty() {
        return Err(SignError::MissingSecret);
    }
    for claim in ["iat", "exp", "nbf"] {
        if payload.get(claim).is_some_and(|value| !value.is_number()) {
            return Err(SignError::ClaimNotANumber(claim));
        }
    }
    // The checks come in the order of the package : the times the payload has already, then the options,
    // then the other claims the payload has already.
    for (option, claim, is_set) in
        [("expiresIn", "exp", options.expires_in.is_some()), ("notBefore", "nbf", options.not_before.is_some())]
    {
        if is_set && payload.contains_key(claim) {
            return Err(SignError::TimeAlreadyInPayload { option, claim });
        }
    }
    for (option, seconds) in [("expiresIn", options.expires_in), ("notBefore", options.not_before)] {
        if seconds.is_some_and(|seconds| !seconds.is_finite() || seconds.fract() != 0.0) {
            return Err(SignError::NotASpan(option));
        }
    }
    let conflicts = [
        ("audience", "aud", options.audience.is_some()),
        ("issuer", "iss", options.issuer.is_some()),
        ("subject", "sub", options.subject.is_some()),
        ("jwtid", "jti", options.jwtid.is_some()),
    ];
    for (option, claim, is_set) in conflicts {
        if is_set && payload.contains_key(claim) {
            return Err(SignError::ClaimAlreadyInPayload { option, claim });
        }
    }

    let mut payload = payload.clone();
    #[expect(clippy::cast_precision_loss, reason = "seconds since 1970 are far below 2^53")]
    let timestamp = payload.get("iat").and_then(Value::as_f64).filter(|iat| *iat != 0.0).unwrap_or(now as f64);
    if options.no_timestamp {
        payload.shift_remove("iat");
    } else {
        payload.insert("iat".to_owned(), json_number(timestamp));
    }
    if let Some(not_before) = options.not_before {
        payload.insert("nbf".to_owned(), json_number(timestamp + not_before));
    }
    if let Some(expires_in) = options.expires_in {
        payload.insert("exp".to_owned(), json_number(timestamp + expires_in));
    }
    if let Some(audience) = &options.audience {
        payload.insert("aud".to_owned(), audience.clone());
    }
    if let Some(issuer) = &options.issuer {
        payload.insert("iss".to_owned(), Value::String(issuer.clone()));
    }
    if let Some(subject) = &options.subject {
        payload.insert("sub".to_owned(), Value::String(subject.clone()));
    }
    if let Some(jwtid) = &options.jwtid {
        payload.insert("jti".to_owned(), Value::String(jwtid.clone()));
    }

    let mut header = Map::new();
    header.insert("alg".to_owned(), Value::String(options.algorithm.name().to_owned()));
    header.insert("typ".to_owned(), Value::String("JWT".to_owned()));
    if let Some(keyid) = &options.keyid {
        header.insert("kid".to_owned(), Value::String(keyid.clone()));
    }

    let mut token = String::new();
    URL_SAFE_NO_PAD.encode_string(Value::Object(header).to_string(), &mut token);
    token.push('.');
    URL_SAFE_NO_PAD.encode_string(Value::Object(payload).to_string(), &mut token);
    let signature = options.algorithm.signature(secret, token.as_bytes());
    token.push('.');
    token.push_str(&signature);
    Ok(token)
}

/// What a token is checked against, besides its signature. All times are in seconds.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct VerifyOptions {
    /// Algorithms accepted. `None` accepts every HMAC algorithm.
    pub algorithms: Option<Vec<Algorithm>>,
    /// When set, `aud` of the token (or one of them) must be one of these.
    pub audience: Option<Vec<String>>,
    /// When set, `iss` of the token must be one of these.
    pub issuer: Option<Vec<String>>,
    /// When set, `sub` of the token must be this.
    pub subject: Option<String>,
    /// When set, `jti` of the token must be this.
    pub jwtid: Option<String>,
    /// Seconds of clock difference tolerated in the `nbf` and `exp` checks.
    pub clock_tolerance: i64,
    /// Skips the `exp` check.
    pub ignore_expiration: bool,
    /// Skips the `nbf` check.
    pub ignore_not_before: bool,
    /// When set, the token must be younger than this many seconds after its `iat` (`maxAge` given as a number).
    pub max_age: Option<i64>,
}

/// Why a token is not accepted. The messages are the ones of the `jsonwebtoken` package.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum VerifyError {
    /// No token.
    #[error("jwt must be provided")]
    Missing,
    /// Not three parts separated by dots.
    #[error("jwt malformed")]
    Malformed,
    /// The parts are not what a token is made of.
    #[error("invalid token")]
    InvalidToken,
    /// The token is not signed.
    #[error("jwt signature is required")]
    SignatureRequired,
    /// No secret to verify the signature with.
    #[error("secret or public key must be provided")]
    MissingSecret,
    /// The algorithm of the header is not accepted.
    #[error("invalid algorithm")]
    InvalidAlgorithm,
    /// The signature is not the one of this secret.
    #[error("invalid signature")]
    InvalidSignature,
    /// `nbf` is not a number.
    #[error("invalid nbf value")]
    InvalidNotBefore,
    /// The token is not valid yet.
    #[error("jwt not active")]
    NotActive,
    /// `exp` is not a number.
    #[error("invalid exp value")]
    InvalidExpiration,
    /// The token expired.
    #[error("jwt expired")]
    Expired,
    /// The audience is not an expected one.
    #[error("jwt audience invalid. expected: {0}")]
    InvalidAudience(String),
    /// The issuer is not an expected one.
    #[error("jwt issuer invalid. expected: {0}")]
    InvalidIssuer(String),
    /// The subject is not the expected one.
    #[error("jwt subject invalid. expected: {0}")]
    InvalidSubject(String),
    /// The id is not the expected one.
    #[error("jwt jwtid invalid. expected: {0}")]
    InvalidJwtId(String),
    /// `maxAge` is asked for and the token has no `iat`.
    #[error("iat required when maxAge is specified")]
    IatRequired,
    /// The token is older than `maxAge`.
    #[error("maxAge exceeded")]
    MaxAgeExceeded,
}

/// What a token is verified with.
#[derive(Clone, Copy)]
enum Key<'a> {
    Secret(&'a [u8]),
    Rsa(&'a RsaKey),
}

/// The algorithms a public key of RSA verifies (`RSA_KEY_ALGS` of `jsonwebtoken`, with PSS).
const RSA_ALGORITHMS: [&str; 6] = ["RS256", "RS384", "RS512", "PS256", "PS384", "PS512"];

/// A public key of RSA, with what verifies its signatures : made once for each algorithm a token names, and kept
/// with the key. A key verifies every token of its issuer for as long as it is kept, and making what verifies
/// copies the large numbers of the key : that is done the first time, not for every token.
#[derive(Debug, Clone)]
pub struct RsaKey {
    key: rsa::PublicKey,
    verifiers: Verifiers,
}

/// What verifies the signatures of a key, by algorithm : each made when the first token names it.
#[derive(Debug, Clone, Default)]
struct Verifiers {
    rs256: OnceLock<rsa::pkcs1v15::VerifyingKey<rsa::sha2::Sha256>>,
    rs384: OnceLock<rsa::pkcs1v15::VerifyingKey<rsa::sha2::Sha384>>,
    rs512: OnceLock<rsa::pkcs1v15::VerifyingKey<rsa::sha2::Sha512>>,
    ps256: OnceLock<rsa::pss::VerifyingKey<rsa::sha2::Sha256>>,
    ps384: OnceLock<rsa::pss::VerifyingKey<rsa::sha2::Sha384>>,
    ps512: OnceLock<rsa::pss::VerifyingKey<rsa::sha2::Sha512>>,
}

/// Two keys are the same when their numbers are : what was made of either says nothing of it.
impl PartialEq for RsaKey {
    fn eq(&self, other: &Self) -> bool {
        self.key == other.key
    }
}

impl Eq for RsaKey {}

impl RsaKey {
    /// The key of a JSON Web Key of RSA : its modulus `n` and its exponent `e`, in unpadded URL-safe Base64.
    #[must_use]
    pub fn of_jwk(modulus: &str, exponent: &str) -> Option<Self> {
        let number = |text: &str| {
            let bytes = URL_SAFE_NO_PAD.decode(text.trim_end_matches('=')).ok()?;
            let bits = u32::try_from(bytes.len().max(1) * 8).ok()?;
            rsa::BoxedUint::from_be_slice(&bytes, bits).ok()
        };
        let key = rsa::PublicKey::new(number(modulus)?, number(exponent)?).ok()?;
        Some(Self { key, verifiers: Verifiers::default() })
    }

    /// Whether `signature` is the one of `input` with this key, by the algorithm named.
    fn verifies(&self, algorithm: &str, input: &[u8], signature: &[u8]) -> bool {
        use rsa::signature::Verifier as _;
        let Verifiers { rs256, rs384, rs512, ps256, ps384, ps512 } = &self.verifiers;
        let key = || self.key.clone();
        match algorithm {
            "RS256" | "RS384" | "RS512" => {
                let Ok(signature) = rsa::pkcs1v15::Signature::try_from(signature) else { return false };
                use rsa::pkcs1v15::VerifyingKey;
                match algorithm {
                    "RS256" => rs256.get_or_init(|| VerifyingKey::new(key())).verify(input, &signature).is_ok(),
                    "RS384" => rs384.get_or_init(|| VerifyingKey::new(key())).verify(input, &signature).is_ok(),
                    _ => rs512.get_or_init(|| VerifyingKey::new(key())).verify(input, &signature).is_ok(),
                }
            }
            "PS256" | "PS384" | "PS512" => {
                let Ok(signature) = rsa::pss::Signature::try_from(signature) else { return false };
                use rsa::pss::VerifyingKey;
                match algorithm {
                    "PS256" => ps256.get_or_init(|| VerifyingKey::new(key())).verify(input, &signature).is_ok(),
                    "PS384" => ps384.get_or_init(|| VerifyingKey::new(key())).verify(input, &signature).is_ok(),
                    _ => ps512.get_or_init(|| VerifyingKey::new(key())).verify(input, &signature).is_ok(),
                }
            }
            _ => false,
        }
    }
}

/// Verifies a token signed with the private key of `key` (`jwt.verify(token, publicKey, options)`) : the checks of
/// [`verify`], the algorithm one of RSA. `options.algorithms` does not apply.
///
/// # Errors
///
/// The first check which fails, see [`VerifyError`].
pub fn verify_rsa(token: &str, key: &RsaKey, options: &VerifyOptions, now: i64) -> Result<Value, VerifyError> {
    verified(token, Key::Rsa(key), options, now)
}

/// The header of a token, without checking it (`jwt.decode(token, { complete: true }).header`). `None` for what
/// is no token.
#[must_use]
pub fn header_of(token: &str) -> Option<Map<String, Value>> {
    let parts: Vec<&str> = token.split('.').collect();
    let [encoded_header, encoded_payload, signature] = parts[..] else { return None };
    decode(encoded_header, encoded_payload, signature).map(|(header, _)| header)
}

/// The payload of a token, without checking it (`jwt.decode(token)`). `None` for what is no token.
#[must_use]
pub fn payload_of(token: &str) -> Option<Value> {
    let parts: Vec<&str> = token.split('.').collect();
    let [encoded_header, encoded_payload, signature] = parts[..] else { return None };
    decode(encoded_header, encoded_payload, signature).map(|(_, payload)| payload)
}

/// Verifies `token` and returns its payload : an object for tokens made by [`sign`], whatever JSON value or text
/// the payload is for others.
///
/// The checks run in this order : shape, signature present, algorithm, signature, `nbf`, `exp`, audience, issuer,
/// subject, id.
///
/// # Errors
///
/// The first check which fails, see [`VerifyError`].
pub fn verify(token: &str, secret: &[u8], options: &VerifyOptions, now: i64) -> Result<Value, VerifyError> {
    verified(token, Key::Secret(secret), options, now)
}

fn verified(token: &str, key: Key<'_>, options: &VerifyOptions, now: i64) -> Result<Value, VerifyError> {
    if token.is_empty() {
        return Err(VerifyError::Missing);
    }
    let parts: Vec<&str> = token.split('.').collect();
    let [encoded_header, encoded_payload, signature] = parts[..] else {
        return Err(VerifyError::Malformed);
    };

    let (header, payload) = decode(encoded_header, encoded_payload, signature).ok_or(VerifyError::InvalidToken)?;

    if signature.trim().is_empty() {
        return Err(VerifyError::SignatureRequired);
    }
    let signed_len = encoded_header.len() + 1 + encoded_payload.len();
    match key {
        Key::Secret(secret) => {
            if secret.is_empty() {
                return Err(VerifyError::MissingSecret);
            }
            let algorithm = header.get("alg").and_then(Value::as_str).and_then(Algorithm::from_name);
            let accepted = options.algorithms.as_deref().unwrap_or(&Algorithm::ALL);
            let algorithm =
                algorithm.filter(|algorithm| accepted.contains(algorithm)).ok_or(VerifyError::InvalidAlgorithm)?;
            let expected = algorithm.signature(secret, &token.as_bytes()[..signed_len]);
            if !bool::from(expected.as_bytes().ct_eq(signature.as_bytes())) {
                return Err(VerifyError::InvalidSignature);
            }
        }
        Key::Rsa(key) => {
            let algorithm = header
                .get("alg")
                .and_then(Value::as_str)
                .filter(|name| RSA_ALGORITHMS.contains(name))
                .ok_or(VerifyError::InvalidAlgorithm)?;
            if !key.verifies(algorithm, &token.as_bytes()[..signed_len], &lenient_base64url_decode(signature)) {
                return Err(VerifyError::InvalidSignature);
            }
        }
    }

    #[expect(clippy::cast_precision_loss, reason = "seconds since 1970 are far below 2^53")]
    let (clock, tolerance) = (now as f64, options.clock_tolerance as f64);
    if let Some(not_before) = payload.get("nbf").filter(|_| !options.ignore_not_before) {
        let not_before = not_before.as_f64().ok_or(VerifyError::InvalidNotBefore)?;
        if not_before > clock + tolerance {
            return Err(VerifyError::NotActive);
        }
    }
    if let Some(expiration) = payload.get("exp").filter(|_| !options.ignore_expiration) {
        let expiration = expiration.as_f64().ok_or(VerifyError::InvalidExpiration)?;
        if clock >= expiration + tolerance {
            return Err(VerifyError::Expired);
        }
    }

    if let Some(audiences) = options.audience.as_deref().filter(|audiences| !audiences.is_empty()) {
        let is_expected =
            |target: &Value| target.as_str().is_some_and(|target| audiences.iter().any(|one| one == target));
        let matches = match payload.get("aud") {
            Some(Value::Array(targets)) => targets.iter().any(is_expected),
            Some(target) => is_expected(target),
            None => false,
        };
        if !matches {
            return Err(VerifyError::InvalidAudience(audiences.join(" or ")));
        }
    }
    if let Some(issuers) = options.issuer.as_deref().filter(|issuers| !issuers.is_empty()) {
        let issuer = payload.get("iss").and_then(Value::as_str);
        if !issuer.is_some_and(|issuer| issuers.iter().any(|one| one == issuer)) {
            return Err(VerifyError::InvalidIssuer(issuers.join(",")));
        }
    }
    if let Some(subject) = options.subject.as_deref().filter(|subject| !subject.is_empty())
        && payload.get("sub").and_then(Value::as_str) != Some(subject)
    {
        return Err(VerifyError::InvalidSubject(subject.to_owned()));
    }
    if let Some(jwtid) = options.jwtid.as_deref().filter(|jwtid| !jwtid.is_empty())
        && payload.get("jti").and_then(Value::as_str) != Some(jwtid)
    {
        return Err(VerifyError::InvalidJwtId(jwtid.to_owned()));
    }
    if let Some(max_age) = options.max_age.filter(|max_age| *max_age != 0) {
        let issued = payload.get("iat").and_then(Value::as_f64).ok_or(VerifyError::IatRequired)?;
        #[expect(clippy::cast_precision_loss, reason = "seconds are far below 2^53")]
        if clock >= issued + max_age as f64 + tolerance {
            return Err(VerifyError::MaxAgeExceeded);
        }
    }

    Ok(payload)
}

/// The header and the payload of a token, when its three parts are what a token is made of.
fn decode(encoded_header: &str, encoded_payload: &str, signature: &str) -> Option<(Map<String, Value>, Value)> {
    let is_base64url =
        |part: &str| part.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_');
    if encoded_header.is_empty()
        || encoded_payload.is_empty()
        || ![encoded_header, encoded_payload, signature].into_iter().all(is_base64url)
    {
        return None;
    }

    let header: Map<String, Value> = serde_json::from_slice(&lenient_base64url_decode(encoded_header)).ok()?;
    let text = String::from_utf8_lossy(&lenient_base64url_decode(encoded_payload)).into_owned();
    let payload = if header.get("typ").and_then(Value::as_str) == Some("JWT") {
        serde_json::from_str(&text).ok()?
    } else {
        // Any other payload is text, unless it happens to be a JSON object or array.
        match serde_json::from_str::<Value>(&text) {
            Ok(value @ (Value::Object(_) | Value::Array(_))) => value,
            _ => Value::String(text),
        }
    };
    Some((header, payload))
}

/// Unpadded URL-safe Base64 the way Node.js reads it : a last group of `n` characters gives `n - 1` bytes, and bits
/// left over are dropped. The input holds characters of the alphabet only.
fn lenient_base64url_decode(text: &str) -> Vec<u8> {
    let value = |character: u8| -> u32 {
        match character {
            b'A'..=b'Z' => u32::from(character - b'A'),
            b'a'..=b'z' => u32::from(character - b'a' + 26),
            b'0'..=b'9' => u32::from(character - b'0' + 52),
            b'-' => 62,
            _ => 63,
        }
    };
    let mut bytes = Vec::with_capacity(text.len() / 4 * 3 + 3);
    for group in text.as_bytes().chunks(4) {
        let sextet = |index: usize| group.get(index).map_or(0, |character| value(*character));
        let bits = sextet(0) << 18 | sextet(1) << 12 | sextet(2) << 6 | sextet(3);
        let [_, first, second, third] = bits.to_be_bytes();
        bytes.extend_from_slice(&[first, second, third][..group.len() - 1]);
    }
    bytes
}

/// A JSON number : an integer when the value is one, as time claims are.
fn json_number(value: f64) -> Value {
    const MAX_SAFE_INTEGER: f64 = 9_007_199_254_740_991.0;
    if value.fract() == 0.0 && value.abs() <= MAX_SAFE_INTEGER {
        #[expect(clippy::cast_possible_truncation, reason = "an integer within the 53 bits a float holds exactly")]
        return Value::from(value as i64);
    }
    serde_json::Number::from_f64(value).map_or(Value::Null, Value::Number)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// What verifies the signatures of a key is made once for each algorithm, the first time a token names it, and
    /// kept with the key : the tokens after it are verified with what is there (the vectors of `tests/jwt_rsa.rs`).
    #[test]
    fn what_verifies_the_signatures_of_a_key_is_made_once() {
        let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/jwt_rsa.json"))
            .expect("the vectors");
        let vectors: Value = serde_json::from_str(&text).expect("JSON");
        let now = vectors["now"].as_i64().expect("a time");
        let case = |name: &str| {
            let cases = vectors["cases"].as_array().expect("cases");
            cases.iter().find(|case| case["name"] == name).unwrap_or_else(|| panic!("the case {name}")).clone()
        };
        let rs256 = case("RS256");
        let key = RsaKey::of_jwk(rs256["key"]["n"].as_str().expect("n"), rs256["key"]["e"].as_str().expect("e"))
            .expect("a key");
        // Nothing is made for a key no token came for.
        assert!(key.verifiers.rs256.get().is_none() && key.verifiers.ps256.get().is_none());
        let verified = |key: &RsaKey, name: &str| {
            let token = case(name)["token"].as_str().expect("a token").to_owned();
            verify_rsa(&token, key, &VerifyOptions::default(), now).is_ok()
        };
        assert!(verified(&key, "RS256"));
        let made = std::ptr::from_ref(key.verifiers.rs256.get().expect("made for the first token"));
        // The next tokens of the algorithm are verified with it ; another algorithm makes its own, once too.
        for _ in 0..3 {
            assert!(verified(&key, "RS256"));
            assert_eq!(std::ptr::from_ref(key.verifiers.rs256.get().expect("kept")), made);
        }
        assert!(key.verifiers.rs384.get().is_none() && key.verifiers.ps256.get().is_none());
        for name in ["RS384", "RS512", "PS256"] {
            assert!(verified(&key, name), "{name}");
        }
        assert!(key.verifiers.rs384.get().is_some() && key.verifiers.rs512.get().is_some());
        assert!(key.verifiers.ps256.get().is_some() && key.verifiers.ps384.get().is_none());
        // A token of another key is not verified by what was made, nor is what is no signature, by any algorithm.
        let other = case("another key");
        let other_key = RsaKey::of_jwk(other["key"]["n"].as_str().expect("n"), other["key"]["e"].as_str().expect("e"))
            .expect("a key");
        assert!(!verified(&other_key, "another key"));
        for algorithm in ["RS256", "PS384", "PS512", "HS256", ""] {
            assert!(!key.verifies(algorithm, b"input", b"no signature"), "{algorithm}");
            assert!(!key.verifies(algorithm, b"input", b""), "{algorithm}");
        }
        // A copy of a key is the same key, whatever was made of either, and verifies the same.
        let copy = key.clone();
        let anew = RsaKey::of_jwk(rs256["key"]["n"].as_str().expect("n"), rs256["key"]["e"].as_str().expect("e"));
        assert_eq!(Some(&copy), anew.as_ref());
        assert_eq!(copy, key);
        assert_ne!(copy, other_key);
        assert!(verified(&copy, "RS512") && verified(&anew.expect("a key"), "PS256"));
    }

    /// `jwt.sign({ _id, name, expiresIn: 259200, iat: 1700000000 }, 'secret', { expiresIn: 259200, issuer: 'AM_JWT' })`.
    const NODE_TOKEN: &str = "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.eyJfaWQiOiI2MDhlYTE1ZTg5MGUwYzRkMjAxMDFhNGQiLCJuYW1lIjoidGVzdCIsImV4cGlyZXNJbiI6MjU5MjAwLCJpYXQiOjE3MDAwMDAwMDAsImV4cCI6MTcwMDI1OTIwMCwiaXNzIjoiQU1fSldUIn0.of6-YW7YfnkpBAhrPYcP8jfyzaA9zFpr0NSWQJNfls0";
    /// `jwt.sign({ a: 1, iat: 1700000000 }, 'secret', { algorithm: 'HS384', issuer: 'AM_JWT' })`.
    const NODE_TOKEN_384: &str = "eyJhbGciOiJIUzM4NCIsInR5cCI6IkpXVCJ9.eyJhIjoxLCJpYXQiOjE3MDAwMDAwMDAsImlzcyI6IkFNX0pXVCJ9.vmC1Vv6e98Q0tlvkT_IHlI4ISlmJOVh3t14-n5fp22ZngRkyTvYZJINwi4xJVaoG";
    /// `jwt.sign({ a: 1, iat: 1700000000 }, 'secret', { algorithm: 'HS512', issuer: 'AM_JWT', audience: 'aud1', subject: 'sub1', keyid: 'kid1', notBefore: 10 })`.
    const NODE_TOKEN_512: &str = "eyJhbGciOiJIUzUxMiIsInR5cCI6IkpXVCIsImtpZCI6ImtpZDEifQ.eyJhIjoxLCJpYXQiOjE3MDAwMDAwMDAsIm5iZiI6MTcwMDAwMDAxMCwiYXVkIjoiYXVkMSIsImlzcyI6IkFNX0pXVCIsInN1YiI6InN1YjEifQ.utT8H7nVo6qZ9J0Pfg3gtu4t9COAwaB6i7qFEISkJsuX-KSPjUtzKocDmRAHzqEEytDRCIHyn7L-bvvvQl0x8Q";
    /// `jwt.sign({ a: 1, iat: 1700000000 }, 'secret', {})`.
    const NODE_TOKEN_NO_EXP: &str = "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.eyJhIjoxLCJpYXQiOjE3MDAwMDAwMDB9.Kyhsshc_ttIN1uv6O8ja2QzegqAnunFUREhg_a5tYoI";
    /// `jwt.sign({ a: 1, iat: 1700000000 }, '', { algorithm: 'none' })`.
    const NODE_TOKEN_NONE: &str = "eyJhbGciOiJub25lIiwidHlwIjoiSldUIn0.eyJhIjoxLCJpYXQiOjE3MDAwMDAwMDB9.";
    /// `jwt.sign('plain text payload', 'secret')`.
    const NODE_TOKEN_TEXT: &str =
        "eyJhbGciOiJIUzI1NiJ9.cGxhaW4gdGV4dCBwYXlsb2Fk.FLLNofikmPehrKZ3t3rYcqwI_SQBy1MIvN2CBIvn4yU";

    const ISSUED_AT: i64 = 1_700_000_000;

    fn object(value: Value) -> Map<String, Value> {
        match value {
            Value::Object(map) => map,
            other => panic!("not an object: {other}"),
        }
    }

    fn am_issuer() -> VerifyOptions {
        VerifyOptions { issuer: Some(vec!["AM_JWT".to_owned()]), ..VerifyOptions::default() }
    }

    #[test]
    fn signs_the_same_token_as_node() {
        let payload = object(
            json!({ "_id": "608ea15e890e0c4d20101a4d", "name": "test", "expiresIn": 259_200, "iat": ISSUED_AT }),
        );
        let options =
            SignOptions { expires_in: Some(259_200.0), issuer: Some("AM_JWT".to_owned()), ..SignOptions::default() };
        assert_eq!(sign(&payload, b"secret", &options, 0).as_deref(), Ok(NODE_TOKEN));

        let payload = object(json!({ "a": 1, "iat": ISSUED_AT }));
        let options =
            SignOptions { algorithm: Algorithm::Hs384, issuer: Some("AM_JWT".to_owned()), ..SignOptions::default() };
        assert_eq!(sign(&payload, b"secret", &options, 0).as_deref(), Ok(NODE_TOKEN_384));

        let options = SignOptions {
            algorithm: Algorithm::Hs512,
            issuer: Some("AM_JWT".to_owned()),
            audience: Some(json!("aud1")),
            subject: Some("sub1".to_owned()),
            keyid: Some("kid1".to_owned()),
            not_before: Some(10.0),
            ..SignOptions::default()
        };
        assert_eq!(sign(&payload, b"secret", &options, 0).as_deref(), Ok(NODE_TOKEN_512));
        assert_eq!(sign(&payload, b"secret", &SignOptions::default(), 0).as_deref(), Ok(NODE_TOKEN_NO_EXP));
    }

    /// A token signed with every option : once what the signing wrote is taken out of its payload, it is signed
    /// again with the same options, and is a token of its own time.
    #[test]
    fn a_payload_is_signed_again_without_what_the_signing_wrote() {
        let options = SignOptions {
            expires_in: Some(60.0),
            not_before: Some(0.0),
            audience: Some(json!(["panel", "tools"])),
            issuer: Some("AM_JWT".to_owned()),
            subject: Some("people".to_owned()),
            jwtid: Some("one".to_owned()),
            ..SignOptions::default()
        };
        let first = sign(&object(json!({ "email": "a@b.co" })), b"secret", &options, ISSUED_AT).expect("signs");
        let mut payload = object(verify(&first, b"secret", &VerifyOptions::default(), ISSUED_AT).expect("verifies"));
        // As it is, the payload is refused : it has the claims the options set.
        assert_eq!(
            sign(&payload, b"secret", &options, ISSUED_AT + 30),
            Err(SignError::TimeAlreadyInPayload { option: "expiresIn", claim: "exp" })
        );
        for claim in WRITTEN_BY_SIGN {
            assert!(payload.shift_remove(claim).is_some(), "{claim} was written by the signing");
        }
        assert_eq!(Value::Object(payload.clone()), json!({ "email": "a@b.co" }));
        let again = sign(&payload, b"secret", &options, ISSUED_AT + 30).expect("signs again");
        let checks = VerifyOptions {
            audience: Some(vec!["tools".to_owned()]),
            issuer: Some(vec!["AM_JWT".to_owned()]),
            subject: Some("people".to_owned()),
            jwtid: Some("one".to_owned()),
            ..VerifyOptions::default()
        };
        let renewed = verify(&again, b"secret", &checks, ISSUED_AT + 31).expect("verifies");
        assert_eq!(renewed["iat"], json!(ISSUED_AT + 30));
        assert_eq!(renewed["exp"], json!(ISSUED_AT + 90));
    }

    #[test]
    fn the_issue_time_is_now_unless_the_payload_has_one() {
        let payload = object(json!({ "a": 1 }));
        let options = SignOptions { expires_in: Some(60.0), ..SignOptions::default() };
        let token = sign(&payload, b"secret", &options, ISSUED_AT).expect("signs");
        let verified = verify(&token, b"secret", &VerifyOptions::default(), ISSUED_AT).expect("verifies");
        assert_eq!(verified, json!({ "a": 1, "iat": ISSUED_AT, "exp": ISSUED_AT + 60 }));

        let token = sign(&payload, b"secret", &SignOptions { no_timestamp: true, ..SignOptions::default() }, ISSUED_AT);
        let verified =
            verify(&token.expect("signs"), b"secret", &VerifyOptions::default(), ISSUED_AT).expect("verifies");
        assert_eq!(verified, json!({ "a": 1 }));
    }

    #[test]
    fn options_can_not_replace_claims_of_the_payload() {
        let payload = object(json!({ "iss": "someone", "exp": 5 }));
        let issuer = SignOptions { issuer: Some("AM_JWT".to_owned()), ..SignOptions::default() };
        assert_eq!(
            sign(&payload, b"secret", &issuer, 0),
            Err(SignError::ClaimAlreadyInPayload { option: "issuer", claim: "iss" })
        );
        // A time the payload has already is said in other words, and before anything else about the options.
        let expires =
            SignOptions { expires_in: Some(1.5), issuer: Some("AM_JWT".to_owned()), ..SignOptions::default() };
        let refused = sign(&payload, b"secret", &expires, 0);
        assert_eq!(refused, Err(SignError::TimeAlreadyInPayload { option: "expiresIn", claim: "exp" }));
        assert_eq!(
            refused.expect_err("refused").to_string(),
            "Bad \"options.expiresIn\" option the payload already has an \"exp\" property."
        );
        assert_eq!(
            sign(&payload, b"secret", &issuer, 0).expect_err("refused").to_string(),
            "Bad \"options.issuer\" option. The payload already has an \"iss\" property."
        );
        // A lifetime is a whole number of seconds : checked before the other claims the payload has already.
        let half = SignOptions { expires_in: Some(1.5), issuer: Some("AM_JWT".to_owned()), ..SignOptions::default() };
        let refused = sign(&object(json!({ "iss": "someone" })), b"secret", &half, 0);
        assert_eq!(refused, Err(SignError::NotASpan("expiresIn")));
        assert_eq!(
            refused.expect_err("refused").to_string(),
            "\"expiresIn\" should be a number of seconds or string representing a timespan"
        );
        let late = SignOptions { not_before: Some(f64::INFINITY), ..SignOptions::default() };
        assert_eq!(sign(&object(json!({})), b"secret", &late, 0), Err(SignError::NotASpan("notBefore")));
        assert_eq!(
            sign(&object(json!({ "iat": "now" })), b"secret", &SignOptions::default(), 0),
            Err(SignError::ClaimNotANumber("iat"))
        );
        assert_eq!(sign(&object(json!({})), b"", &SignOptions::default(), 0), Err(SignError::MissingSecret));
    }

    #[test]
    fn verifies_tokens_of_node() {
        let expected = json!({
            "_id": "608ea15e890e0c4d20101a4d", "name": "test", "expiresIn": 259_200,
            "iat": ISSUED_AT, "exp": ISSUED_AT + 259_200, "iss": "AM_JWT",
        });
        assert_eq!(verify(NODE_TOKEN, b"secret", &am_issuer(), ISSUED_AT + 1), Ok(expected.clone()));
        assert_eq!(verify(NODE_TOKEN, b"secret", &VerifyOptions::default(), ISSUED_AT + 1), Ok(expected));
        assert_eq!(
            verify(NODE_TOKEN_384, b"secret", &am_issuer(), ISSUED_AT),
            Ok(json!({ "a": 1, "iat": ISSUED_AT, "iss": "AM_JWT" }))
        );
        assert_eq!(
            verify(NODE_TOKEN_NO_EXP, b"secret", &VerifyOptions::default(), i64::MAX / 2),
            Ok(json!({ "a": 1, "iat": ISSUED_AT }))
        );
        assert_eq!(
            verify(NODE_TOKEN_TEXT, b"secret", &VerifyOptions::default(), ISSUED_AT),
            Ok(json!("plain text payload"))
        );
    }

    #[test]
    fn expiration_is_exclusive() {
        let expires_at = ISSUED_AT + 259_200;
        assert!(verify(NODE_TOKEN, b"secret", &am_issuer(), expires_at - 1).is_ok());
        assert_eq!(verify(NODE_TOKEN, b"secret", &am_issuer(), expires_at), Err(VerifyError::Expired));
        assert_eq!(verify(NODE_TOKEN, b"secret", &am_issuer(), expires_at + 1_000_000), Err(VerifyError::Expired));

        let tolerant = VerifyOptions { clock_tolerance: 30, ..am_issuer() };
        assert!(verify(NODE_TOKEN, b"secret", &tolerant, expires_at + 29).is_ok());
        assert_eq!(verify(NODE_TOKEN, b"secret", &tolerant, expires_at + 30), Err(VerifyError::Expired));

        let ignoring = VerifyOptions { ignore_expiration: true, ..am_issuer() };
        assert!(verify(NODE_TOKEN, b"secret", &ignoring, expires_at + 1_000_000).is_ok());
    }

    #[test]
    fn not_before_is_inclusive() {
        let options = VerifyOptions::default();
        assert_eq!(verify(NODE_TOKEN_512, b"secret", &options, ISSUED_AT + 5), Err(VerifyError::NotActive));
        assert_eq!(
            verify(NODE_TOKEN_512, b"secret", &options, ISSUED_AT + 10),
            Ok(
                json!({ "a": 1, "iat": ISSUED_AT, "nbf": ISSUED_AT + 10, "aud": "aud1", "iss": "AM_JWT", "sub": "sub1" })
            )
        );
        let ignoring = VerifyOptions { ignore_not_before: true, ..VerifyOptions::default() };
        assert!(verify(NODE_TOKEN_512, b"secret", &ignoring, ISSUED_AT).is_ok());
    }

    #[test]
    fn a_token_of_another_secret_or_a_changed_token_is_refused() {
        let now = ISSUED_AT + 1;
        assert_eq!(verify(NODE_TOKEN, b"secret2", &am_issuer(), now), Err(VerifyError::InvalidSignature));
        assert_eq!(verify(NODE_TOKEN, b"", &am_issuer(), now), Err(VerifyError::MissingSecret));

        // The payload of another token under the signature of this one.
        let parts: Vec<&str> = NODE_TOKEN.split('.').collect();
        let other: Vec<&str> = NODE_TOKEN_NO_EXP.split('.').collect();
        let forged = format!("{}.{}.{}", parts[0], other[1], parts[2]);
        assert_eq!(verify(&forged, b"secret", &VerifyOptions::default(), now), Err(VerifyError::InvalidSignature));

        // The same signature bytes written with padding are not the signature.
        let padded = format!("{NODE_TOKEN}=");
        assert_eq!(verify(&padded, b"secret", &am_issuer(), now), Err(VerifyError::InvalidToken));
    }

    #[test]
    fn unsigned_and_unknown_algorithms_are_refused() {
        assert_eq!(
            verify(NODE_TOKEN_NONE, b"secret", &VerifyOptions::default(), ISSUED_AT),
            Err(VerifyError::SignatureRequired)
        );

        // "alg": "none" with a signature attached.
        let none_signed = format!("{NODE_TOKEN_NONE}abc");
        assert_eq!(
            verify(&none_signed, b"secret", &VerifyOptions::default(), ISSUED_AT),
            Err(VerifyError::InvalidAlgorithm)
        );

        let only_256 = VerifyOptions { algorithms: Some(vec![Algorithm::Hs256]), ..VerifyOptions::default() };
        assert_eq!(verify(NODE_TOKEN_384, b"secret", &only_256, ISSUED_AT), Err(VerifyError::InvalidAlgorithm));
        assert!(verify(NODE_TOKEN, b"secret", &only_256, ISSUED_AT).is_ok());
    }

    #[test]
    fn claims_are_checked_against_the_options() {
        let now = ISSUED_AT + 10;
        let wrong_issuer = VerifyOptions { issuer: Some(vec!["OTHER".to_owned()]), ..VerifyOptions::default() };
        assert_eq!(
            verify(NODE_TOKEN, b"secret", &wrong_issuer, now),
            Err(VerifyError::InvalidIssuer("OTHER".to_owned()))
        );
        assert_eq!(
            verify(NODE_TOKEN, b"secret", &wrong_issuer, now).expect_err("refused").to_string(),
            "jwt issuer invalid. expected: OTHER"
        );
        // A token without an issuer does not pass an issuer check.
        assert_eq!(
            verify(NODE_TOKEN_NO_EXP, b"secret", &am_issuer(), now),
            Err(VerifyError::InvalidIssuer("AM_JWT".to_owned()))
        );

        let one_of =
            VerifyOptions { issuer: Some(vec!["OTHER".to_owned(), "AM_JWT".to_owned()]), ..VerifyOptions::default() };
        assert!(verify(NODE_TOKEN, b"secret", &one_of, now).is_ok());

        let audience =
            |audience: &str| VerifyOptions { audience: Some(vec![audience.to_owned()]), ..VerifyOptions::default() };
        assert!(verify(NODE_TOKEN_512, b"secret", &audience("aud1"), now).is_ok());
        assert_eq!(
            verify(NODE_TOKEN_512, b"secret", &audience("aud2"), now),
            Err(VerifyError::InvalidAudience("aud2".to_owned()))
        );
        assert_eq!(
            verify(NODE_TOKEN, b"secret", &audience("aud1"), now),
            Err(VerifyError::InvalidAudience("aud1".to_owned()))
        );

        let subject = VerifyOptions { subject: Some("sub2".to_owned()), ..VerifyOptions::default() };
        assert_eq!(
            verify(NODE_TOKEN_512, b"secret", &subject, now),
            Err(VerifyError::InvalidSubject("sub2".to_owned()))
        );
        let jwtid = VerifyOptions { jwtid: Some("id1".to_owned()), ..VerifyOptions::default() };
        assert_eq!(verify(NODE_TOKEN_512, b"secret", &jwtid, now), Err(VerifyError::InvalidJwtId("id1".to_owned())));
    }

    #[test]
    fn text_which_is_not_a_token() {
        let options = VerifyOptions::default();
        assert_eq!(verify("", b"secret", &options, 0), Err(VerifyError::Missing));
        assert_eq!(verify("abc.def", b"secret", &options, 0), Err(VerifyError::Malformed));
        assert_eq!(verify("a.b.c.d", b"secret", &options, 0), Err(VerifyError::Malformed));
        assert_eq!(verify("abc.def.ghi", b"secret", &options, 0), Err(VerifyError::InvalidToken));
        assert_eq!(verify("..", b"secret", &options, 0), Err(VerifyError::InvalidToken));
        assert_eq!(verify("a b.c.d", b"secret", &options, 0), Err(VerifyError::InvalidToken));
        // A header which is JSON, but not an object.
        let array_header = format!("{}.e30.sig", URL_SAFE_NO_PAD.encode("[1]"));
        assert_eq!(verify(&array_header, b"secret", &options, 0), Err(VerifyError::InvalidToken));
    }

    #[test]
    fn time_claims_which_are_not_numbers_are_refused() {
        let token_with = |payload: Value| {
            let header = URL_SAFE_NO_PAD.encode(r#"{"alg":"HS256","typ":"JWT"}"#);
            let body = URL_SAFE_NO_PAD.encode(payload.to_string());
            let input = format!("{header}.{body}");
            let signature = Algorithm::Hs256.signature(b"secret", input.as_bytes());
            format!("{input}.{signature}")
        };
        let options = VerifyOptions::default();
        assert_eq!(
            verify(&token_with(json!({ "exp": "tomorrow" })), b"secret", &options, 0),
            Err(VerifyError::InvalidExpiration)
        );
        assert_eq!(
            verify(&token_with(json!({ "nbf": "yesterday" })), b"secret", &options, 0),
            Err(VerifyError::InvalidNotBefore)
        );
        assert_eq!(verify(&token_with(json!({ "exp": 10.5 })), b"secret", &options, 10), Ok(json!({ "exp": 10.5 })));
        assert_eq!(verify(&token_with(json!({ "exp": 10.5 })), b"secret", &options, 11), Err(VerifyError::Expired));
    }

    #[test]
    fn base64url_is_read_like_node() {
        assert_eq!(lenient_base64url_decode("aGVsbG8"), b"hello");
        assert_eq!(lenient_base64url_decode("aGVs"), b"hel");
        assert_eq!(lenient_base64url_decode("a"), b"");
        assert_eq!(lenient_base64url_decode("-_-_"), [0xfb, 0xff, 0xbf]);
    }
}
