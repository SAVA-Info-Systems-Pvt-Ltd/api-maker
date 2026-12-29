//! How each service of a Supabase stack checks the user token of a request, and its words when it refuses one :
//! PostgREST (`/rest/v1`, `/graphql/v1`), Auth (GoTrue), Storage, Realtime, and the Edge Runtime (`verify_jwt` of a function). Each
//! one reads a token in its own order, takes its own algorithms with its own leeway, and says why it refused a token in
//! its own words. Here as Supabase CLI 3.6.0 serves them (PostgREST v16.7, GoTrue v2.199.0, storage-api v1.106.5,
//! edge-runtime v1.81.0) : each rule and each text was measured there with the same tokens (`tokens_tests.rs`).
//!
//! The keys : the JWT secret (no key id), the project's keys of ES256 (with their ids), and the keys the issuers of
//! `[auth.third_party]` publish. Auth takes the project's own keys alone. A key of an issuer takes the tokens of that issuer
//! alone : Supabase's PostgREST, Storage and Edge Runtime take a token of another `iss` it signed, the engine refuses it as
//! if that key were not there.

use std::collections::HashSet;
use std::sync::LazyLock;

use base64::Engine as _;
use base64::alphabet;
use base64::engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig};
use hmac::{Hmac, KeyInit};
use parking_lot::RwLock;
use ring::signature::{ECDSA_P256_SHA256_FIXED, UnparsedPublicKey};
use serde_json::{Map, Value};
use sha2::{Digest as _, Sha256};

use am_supabase::rest::error::ApiError;

/// The keys a token may be signed with.
#[derive(Debug, Clone)]
pub struct Keys<'a> {
    /// The JWT secret : HS256, and HS384, HS512 where the service takes them.
    pub secret: &'a [u8],
    /// The project's own keys, with their ids.
    pub own: &'a [(String, OwnKey)],
    /// The keys the issuers of `[auth.third_party]` publish, each with its issuer.
    pub outside: &'a [(String, Value)],
}

/// A key of the project which a token names by its id (`kid`).
#[derive(Debug, Clone, PartialEq)]
pub enum OwnKey {
    /// ES256 : the public point (65 bytes), and its JWK.
    Point(Vec<u8>, Value),
    /// Another one, as its JWK : RSA, a secret (`oct`), another curve.
    Jwk(Value),
}

impl OwnKey {
    /// The key of a JWK : its public half, or the whole of a secret.
    #[must_use]
    pub fn of(jwk: &Value) -> Self {
        let text = |name: &str| jwk.get(name).and_then(Value::as_str).unwrap_or_default();
        let mut public = jwk.clone();
        if let Some(fields) = public.as_object_mut().filter(|_| text("kty") != "oct") {
            for private in ["d", "p", "q", "dp", "dq", "qi", "oth"] {
                fields.remove(private);
            }
            fields.insert("key_ops".to_owned(), serde_json::json!(["verify"]));
        }
        let half = |name: &str| base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(text(name)).ok();
        match (text("kty"), text("crv"), half("x"), half("y")) {
            ("EC", "P-256", Some(x), Some(y)) if x.len() == 32 && y.len() == 32 => {
                Self::Point([&[4], x.as_slice(), y.as_slice()].concat(), public)
            }
            _ => Self::Jwk(public),
        }
    }

    /// The point of a key of ES256.
    #[must_use]
    pub fn point(&self) -> Option<&[u8]> {
        match self {
            Self::Point(point, _) => Some(point),
            Self::Jwk(_) => None,
        }
    }

    /// The JWK everybody may see. A secret has none.
    #[must_use]
    pub fn published(&self) -> Option<Value> {
        let (Self::Point(_, jwk) | Self::Jwk(jwk)) = self;
        (jwk.get("kty").and_then(Value::as_str) != Some("oct")).then(|| jwk.clone())
    }

    /// Whether the key is of the kind an algorithm needs.
    #[must_use]
    pub fn fits(&self, algorithm: &str) -> bool {
        match self {
            Self::Point(..) => algorithm == "ES256",
            Self::Jwk(jwk) => jwk_fits(jwk, algorithm),
        }
    }

    /// Whether the key signed something.
    #[must_use]
    pub fn verifies(&self, algorithm: &str, signed: &[u8], signature: &[u8]) -> bool {
        match self {
            Self::Point(point, _) => {
                algorithm == "ES256"
                    && Checked::once([point, signed, signature], || {
                        UnparsedPublicKey::new(&ECDSA_P256_SHA256_FIXED, point).verify(signed, signature).is_ok()
                    })
            }
            Self::Jwk(jwk) if jwk.get("kty").and_then(Value::as_str) == Some("oct") => {
                let secret = jwk.get("k").and_then(Value::as_str).unwrap_or_default();
                let secret = base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(secret);
                secret.is_ok_and(|secret| !secret.is_empty() && hmac_verifies(algorithm, &secret, signed, signature))
            }
            Self::Jwk(jwk) => crate::oidc::key_verifies(jwk, algorithm, signed, signature),
        }
    }
}

/// Whether a JWK is of the kind an algorithm needs, and of its own `alg` when it names one.
fn jwk_fits(jwk: &Value, algorithm: &str) -> bool {
    let text = |name: &str| jwk.get(name).and_then(Value::as_str);
    if text("alg").is_some_and(|named| named != algorithm) || text("use").is_some_and(|used| used != "sig") {
        return false;
    }
    match text("kty").unwrap_or_default() {
        "RSA" => matches!(algorithm, "RS256" | "RS384" | "RS512" | "PS256" | "PS384" | "PS512"),
        "EC" => matches!(
            (text("crv").unwrap_or_default(), algorithm),
            ("P-256", "ES256") | ("P-384", "ES384") | ("P-521", "ES512")
        ),
        "OKP" => algorithm == "EdDSA",
        "oct" => matches!(algorithm, "HS256" | "HS384" | "HS512"),
        _ => false,
    }
}

/// A key a token may have been signed with.
#[derive(Debug, Clone, Copy)]
enum Key<'a> {
    Secret(&'a [u8]),
    Own(&'a str, &'a OwnKey),
    Outside(&'a str, &'a Value),
}

/// The signatures of the project's own key which were found right lately, by the SHA-256 of the key, of what is signed and of
/// the signature. An app sends the token of a person with each of its requests for an hour, and the curve costs a short request
/// a third of its work. Nothing is believed longer by it : the claims of a token, its times too, are read at every request, and
/// another key, text or signature has another digest. One which is wrong is not kept.
///
/// In two halves : when the new one is full it takes the place of the older one, so the ones in use stay, and it never grows.
#[derive(Debug, Default)]
struct Checked {
    new: HashSet<[u8; 32]>,
    older: HashSet<[u8; 32]>,
}

static CHECKED: LazyLock<RwLock<Checked>> = LazyLock::new(RwLock::default);

impl Checked {
    /// The most signatures of one half.
    const MOST: usize = 4096;

    /// Whether a signature is right : `check` says it the first time.
    fn once(of: [&[u8]; 3], check: impl FnOnce() -> bool) -> bool {
        let mut digest = Sha256::new();
        for part in of {
            digest.update((part.len() as u64).to_le_bytes());
            digest.update(part);
        }
        let digest: [u8; 32] = digest.finalize().into();
        let (is_new, is_older) = {
            let kept = CHECKED.read();
            (kept.new.contains(&digest), kept.older.contains(&digest))
        };
        if is_new {
            return true;
        }
        let right = is_older || check();
        if right {
            CHECKED.write().keep(digest);
        }
        right
    }

    fn keep(&mut self, digest: [u8; 32]) {
        if self.new.len() >= Self::MOST {
            self.older = std::mem::take(&mut self.new);
        }
        self.new.insert(digest);
    }
}

impl Key<'_> {
    fn kid(&self) -> Option<&str> {
        match self {
            Self::Secret(_) => None,
            Self::Own(kid, _) => Some(kid),
            Self::Outside(_, jwk) => jwk.get("kid").and_then(Value::as_str),
        }
    }

    /// Whether the key is of the kind the algorithm needs, and of its own `alg` when it names one.
    fn fits(&self, algorithm: &str) -> bool {
        match self {
            Self::Secret(_) => matches!(algorithm, "HS256" | "HS384" | "HS512"),
            Self::Own(_, key) => key.fits(algorithm),
            // (The key an issuer publishes is never a secret.)
            Self::Outside(_, jwk) => jwk.get("kty").and_then(Value::as_str) != Some("oct") && jwk_fits(jwk, algorithm),
        }
    }

    fn verifies(&self, algorithm: &str, signed: &[u8], signature: &[u8]) -> bool {
        match self {
            Self::Secret(secret) => hmac_verifies(algorithm, secret, signed, signature),
            Self::Own(_, key) => key.verifies(algorithm, signed, signature),
            Self::Outside(_, jwk) => crate::oidc::key_verifies(jwk, algorithm, signed, signature),
        }
    }

    /// Whether the key signed the token : its signature, and for a key of an issuer, a token of that issuer (the claims
    /// read before the signature was checked).
    fn signed(&self, algorithm: &str, signed: &[u8], signature: &[u8], claims: Option<&Map<String, Value>>) -> bool {
        self.verifies(algorithm, signed, signature) && self.takes_issuer_of(claims)
    }

    /// A key of an issuer signs the tokens of that issuer alone.
    fn takes_issuer_of(&self, claims: Option<&Map<String, Value>>) -> bool {
        match self {
            Self::Outside(issuer, _) => claims
                .and_then(|claims| claims.get("iss"))
                .and_then(Value::as_str)
                .is_some_and(|said| crate::oidc::same_issuer(issuer, said)),
            _ => true,
        }
    }
}

fn hmac_verifies(algorithm: &str, secret: &[u8], signed: &[u8], signature: &[u8]) -> bool {
    fn with<M: hmac::Mac + KeyInit>(secret: &[u8], signed: &[u8], signature: &[u8]) -> bool {
        <M as KeyInit>::new_from_slice(secret).is_ok_and(|mut mac| {
            mac.update(signed);
            mac.verify_slice(signature).is_ok()
        })
    }
    match algorithm {
        "HS256" => with::<Hmac<sha2::Sha256>>(secret, signed, signature),
        "HS384" => with::<Hmac<sha2::Sha384>>(secret, signed, signature),
        "HS512" => with::<Hmac<sha2::Sha512>>(secret, signed, signature),
        _ => false,
    }
}

impl<'a> Keys<'a> {
    /// Every key : the secret, the project's own, those of the issuers.
    fn all(&self) -> impl Iterator<Item = Key<'a>> + '_ {
        std::iter::once(Key::Secret(self.secret))
            .chain(self.own.iter().map(|(kid, key)| Key::Own(kid, key)))
            .chain(self.outside.iter().map(|(issuer, jwk)| Key::Outside(issuer.as_str(), jwk)))
    }
}

/// Base64 URL as PostgREST, Storage and the Edge Runtime read it : with or without padding, any bits after the last byte.
const LENIENT: GeneralPurpose = GeneralPurpose::new(
    &alphabet::URL_SAFE,
    GeneralPurposeConfig::new()
        .with_encode_padding(false)
        .with_decode_padding_mode(DecodePaddingMode::Indifferent)
        .with_decode_allow_trailing_bits(true),
);

fn lenient(part: &str) -> Option<Vec<u8>> {
    LENIENT.decode(part).ok()
}

/// A JSON object, or nothing for anything else.
fn object_of(bytes: &[u8]) -> Option<Map<String, Value>> {
    match serde_json::from_slice(bytes).ok()? {
        Value::Object(map) => Some(map),
        _ => None,
    }
}

/// The text of the algorithm of a header, when it is a text.
fn algorithm_of(header: &Map<String, Value>) -> Option<&str> {
    header.get("alg").and_then(Value::as_str)
}

/// A claim of time : `None` when it is not there (or `null`), `Err` when it is no number.
fn time_claim(claims: &Map<String, Value>, name: &str) -> Result<Option<f64>, ()> {
    match claims.get(name) {
        None | Some(Value::Null) => Ok(None),
        Some(value) => value.as_f64().map(Some).ok_or(()),
    }
}

// ───────────────────────────────────────────── Realtime

/// Checks a token as Realtime does (a join, a new token of a channel, a broadcast over HTTP) : three parts, claims and a header it
/// reads, a key of the kind its algorithm needs with the id it names (HS256, HS384 and HS512 : the secret, unless a secret has that
/// id), the signature, then `exp` without leeway.
///
/// Two things are taken here which Realtime refuses : a token which names no key id when one of the project's keys signed it,
/// and one without `role` or `exp` (who asks is nobody then, and it does not end).
///
/// # Errors
///
/// Realtime's code and words.
pub fn realtime(token: &str, keys: &Keys<'_>, now: i64) -> Result<Map<String, Value>, (&'static str, String)> {
    let malformed = || ("MalformedJWT", "The token provided is not a valid JWT".to_owned());
    let token: String = token.chars().filter(|letter| !letter.is_whitespace()).collect();
    let parts: Vec<&str> = token.split('.').collect();
    let [header, payload, signature] = parts[..] else { return Err(malformed()) };
    let claims = lenient(payload).as_deref().and_then(object_of).ok_or_else(malformed)?;
    let header = lenient(header).as_deref().and_then(object_of).ok_or_else(malformed)?;
    let kid = header.get("kid").and_then(Value::as_str);
    let unsigned = |kid: Option<&str>| {
        let of = kid.map(|kid| format!(" for key ID (kid) {kid:?}")).unwrap_or_default();
        let said = format!("Failed to generate JWT signer{of}, check your JWT secret or JWKS configuration");
        ("JwtSignerError", said)
    };
    let algorithm = algorithm_of(&header).unwrap_or_default();
    let (signed, _) = token.rsplit_once('.').ok_or_else(malformed)?;
    let wrong = || ("JwtSignatureError", "Failed to validate JWT signature".to_owned());
    let signature = lenient(signature).ok_or_else(wrong)?;
    let of_kind: Vec<Key<'_>> = keys.all().filter(|key| key.fits(algorithm)).collect();
    if of_kind.is_empty() {
        let known = ["RS", "ES", "Ed"].iter().any(|kind| algorithm.starts_with(kind));
        return Err(unsigned(kid.filter(|_| known)));
    }
    let is_signed = |key: &Key<'_>| key.signed(algorithm, signed.as_bytes(), &signature, Some(&claims));
    match of_kind.iter().find(|key| kid.is_some() && key.kid() == kid) {
        Some(key) if is_signed(key) => {}
        Some(_) => return Err(wrong()),
        None if algorithm.starts_with("HS") => {
            if !of_kind.iter().filter(|key| matches!(key, Key::Secret(_))).any(is_signed) {
                return Err(wrong());
            }
        }
        None if kid.is_none() && of_kind.iter().any(is_signed) => {}
        None => return Err(unsigned(kid)),
    }
    let odd = |claim: &str| ("InvalidJWTToken", format!("JWT claim `{claim}` is invalid"));
    match time_claim(&claims, "exp") {
        Ok(Some(ends)) if ends.round() <= now as f64 => {
            let since = (now as f64 - ends.round()) as i64;
            return Err(("InvalidJWTToken", format!("Token has expired {since} seconds ago")));
        }
        Ok(_) => {}
        Err(()) => return Err(odd("exp")),
    }
    time_claim(&claims, "iat").map_err(|()| odd("iat"))?;
    Ok(claims)
}

// ───────────────────────────────────────────── PostgREST

/// The answer of PostgREST to a token it refused : `PGRST301` for the token itself, `PGRST303` for its claims, each with
/// PostgREST's challenge (`WWW-Authenticate`).
fn postgrest_refused(message: &str) -> ApiError {
    ApiError::jwt(message)
}

fn postgrest_claims(message: &str) -> ApiError {
    ApiError::jwt_claims(message)
}

/// The leeway of PostgREST on `exp`, `nbf` and `iat`, in seconds.
const POSTGREST_LEEWAY: f64 = 30.0;

/// Checks a token as PostgREST does (`/rest/v1`, and `/graphql/v1`, which it serves too) : three parts, a header it
/// reads, the keys which fit its algorithm and its key id, one which verifies it, claims which are an object, then
/// `exp`, `nbf` and `iat` with 30 seconds of leeway.
///
/// # Errors
///
/// PostgREST's answer : `PGRST301` (the token) or `PGRST303` (its claims), 401.
pub fn postgrest(token: &str, keys: &Keys<'_>, now: i64) -> Result<Map<String, Value>, ApiError> {
    let parts: Vec<&str> = token.split('.').collect();
    let [header, payload, signature] = parts[..] else {
        return Err(postgrest_refused(&format!("Expected 3 parts in JWT; got {}", parts.len())));
    };
    let failed = || postgrest_refused("JWT cryptographic operation failed");
    let header = lenient(header).as_deref().and_then(object_of).ok_or_else(failed)?;
    let algorithm = algorithm_of(&header).ok_or_else(failed)?;
    if algorithm == "none" {
        return Err(postgrest_refused("Wrong or unsupported encoding algorithm")
            .details("JWT is unsecured but expected 'alg' was not 'none'"));
    }
    const KNOWN: [&str; 13] = [
        "HS256", "HS384", "HS512", "RS256", "RS384", "RS512", "ES256", "ES384", "ES512", "PS256", "PS384", "PS512",
        "EdDSA",
    ];
    if !KNOWN.contains(&algorithm) {
        return Err(failed());
    }
    let kid = match header.get("kid") {
        None => None,
        Some(Value::String(kid)) => Some(kid.as_str()),
        Some(_) => return Err(failed()),
    };
    let signature = lenient(signature).ok_or_else(failed)?;
    let bytes = lenient(payload).ok_or_else(failed)?;
    let unchecked = object_of(&bytes);
    // A key fits when it is of the kind of the algorithm, and has the key id of the token when the token names one.
    let fitting: Vec<Key<'_>> = keys
        .all()
        .filter(|key| key.fits(algorithm))
        .filter(|key| kid.is_none_or(|kid| key.kid() == Some(kid)))
        .collect();
    if fitting.is_empty() {
        return Err(postgrest_refused("No suitable key or wrong key type")
            .details("No suitable key was found to decode the JWT"));
    }
    let signed = token.rsplit_once('.').map_or(token, |(signed, _)| signed);
    if !fitting.iter().any(|key| key.signed(algorithm, signed.as_bytes(), &signature, unchecked.as_ref())) {
        return Err(postgrest_refused("No suitable key or wrong key type")
            .details("None of the keys was able to decode the JWT"));
    }
    let claims = unchecked.ok_or_else(|| postgrest_claims("Parsing claims failed"))?;
    let now = now as f64;
    let number = |name: &str| {
        time_claim(&claims, name).map_err(|()| postgrest_claims(&format!("The JWT '{name}' claim must be a number")))
    };
    if number("exp")?.is_some_and(|exp| now > exp + POSTGREST_LEEWAY) {
        return Err(postgrest_claims("JWT expired"));
    }
    if number("nbf")?.is_some_and(|nbf| nbf > now + POSTGREST_LEEWAY) {
        return Err(postgrest_claims("JWT not yet valid"));
    }
    if number("iat")?.is_some_and(|iat| iat > now + POSTGREST_LEEWAY) {
        return Err(postgrest_claims("JWT issued at future"));
    }
    let is_audience = match claims.get("aud") {
        None | Some(Value::Null | Value::String(_)) => true,
        Some(Value::Array(all)) => all.iter().all(Value::is_string),
        Some(_) => false,
    };
    if !is_audience {
        return Err(postgrest_claims("The JWT 'aud' claim must be a string or an array of strings"));
    }
    Ok(claims)
}

// ───────────────────────────────────────────── Auth (GoTrue)

/// The algorithms Auth takes (`GOTRUE_JWT_VALID_METHODS` of the CLI).
const GOTRUE_METHODS: [&str; 3] = ["HS256", "RS256", "ES256"];
/// The algorithms the library of Auth (golang-jwt v5) knows.
const GOLANG_JWT_METHODS: [&str; 14] = [
    "HS256", "HS384", "HS512", "RS256", "RS384", "RS512", "ES256", "ES384", "ES512", "PS256", "PS384", "PS512",
    "EdDSA", "none",
];

/// Checks a token as Auth does (golang-jwt v5 and Auth's own key lookup) : three parts, a header and claims it decodes
/// (Base64 without padding), an algorithm it takes, the secret for HS256 and else the project's key of the
/// token's key id, the signature, then `exp` and `nbf` without leeway. Only the project's own keys.
///
/// # Errors
///
/// What Auth says after `invalid JWT: unable to parse or verify signature, ` (403 `bad_jwt`).
pub fn gotrue(token: &str, keys: &Keys<'_>, now: i64) -> Result<Map<String, Value>, String> {
    let parts: Vec<&str> = token.split('.').collect();
    let [header, payload, signature] = parts[..] else {
        return Err("token is malformed: token contains an invalid number of segments".to_owned());
    };
    let header = go_base64(header).map_err(|at| {
        format!("token is malformed: could not base64 decode header: illegal base64 data at input byte {at}")
    })?;
    let header = go_unmarshal(&header, "map[string]interface {}")
        .map_err(|said| format!("token is malformed: could not JSON decode header: {said}"))?;
    let payload = go_base64(payload).map_err(|at| {
        format!("token is malformed: could not base64 decode claim: illegal base64 data at input byte {at}")
    })?;
    let claims = go_unmarshal(&payload, "tokens.AccessTokenClaims")
        .and_then(|claims| go_numeric_dates(&claims).map(|()| claims))
        .map_err(|said| format!("token is malformed: could not JSON decode claim: {said}"))?;
    let algorithm = match header.get("alg") {
        Some(Value::String(algorithm)) => algorithm.as_str(),
        _ => return Err("token is unverifiable: signing method (alg) is unspecified".to_owned()),
    };
    if !GOLANG_JWT_METHODS.contains(&algorithm) {
        return Err("token is unverifiable: signing method (alg) is unavailable".to_owned());
    }
    if !GOTRUE_METHODS.contains(&algorithm) {
        return Err(format!("token signature is invalid: signing method {algorithm} is invalid"));
    }
    let named = match header.get("kid") {
        Some(Value::String(kid)) => keys.own.iter().find(|(id, _)| id == kid).map(|(id, key)| Key::Own(id, key)),
        _ => None,
    };
    let key = if algorithm == "HS256" {
        // (A secret which has an id is one of the project's keys ; the JWT secret has none.)
        named.filter(|key| key.fits(algorithm)).unwrap_or(Key::Secret(keys.secret))
    } else {
        let found = named;
        found.ok_or_else(|| {
            format!(
                "token is unverifiable: error while executing keyfunc: unrecognized JWT kid {} for algorithm {algorithm}",
                go_value(header.get("kid"))
            )
        })?
    };
    let signature = go_base64(signature).map_err(|at| {
        format!("token is malformed: could not base64 decode signature: illegal base64 data at input byte {at}")
    })?;
    let signed = token.rsplit_once('.').map_or(token, |(signed, _)| signed);
    if !key.verifies(algorithm, signed.as_bytes(), &signature) {
        // A token which names a key of another kind than its algorithm needs says so.
        let why = match algorithm {
            "HS256" => "signature is invalid",
            "RS256" if key.fits("RS256") => "crypto/rsa: verification error",
            "RS256" => "key is of invalid type: RSA verify expects *rsa.PublicKey",
            _ => "crypto/ecdsa: verification error",
        };
        return Err(format!("token signature is invalid: {why}"));
    }
    let now = now as f64;
    let mut invalid = Vec::new();
    if claims.get("exp").and_then(go_number).is_some_and(|exp| now >= exp) {
        invalid.push("token is expired");
    }
    if claims.get("nbf").and_then(go_number).is_some_and(|nbf| now < nbf) {
        invalid.push("token is not valid yet");
    }
    if !invalid.is_empty() {
        return Err(format!("token has invalid claims: {}", invalid.join(", ")));
    }
    Ok(claims)
}

/// A number of a claim of time as golang-jwt reads it : a number, or a text which is one.
fn go_number(value: &Value) -> Option<f64> {
    match value {
        Value::Number(number) => number.as_f64(),
        Value::String(text) => number_in(text),
        _ => None,
    }
}

/// A text which is a JSON number, as a number.
fn number_in(text: &str) -> Option<f64> {
    serde_json::from_str::<serde_json::Number>(text).ok().and_then(|number| number.as_f64())
}

/// `exp`, `nbf` and `iat` as golang-jwt reads them (`NumericDate`) : a number, `null`, or a text which is a number.
fn go_numeric_dates(claims: &Map<String, Value>) -> Result<(), String> {
    for name in ["exp", "nbf", "iat"] {
        let said = match claims.get(name) {
            None | Some(Value::Null | Value::Number(_)) => continue,
            Some(Value::String(text)) if number_in(text).is_some() => continue,
            Some(Value::String(text)) => format!("string {}", go_quote(text)),
            Some(other) => go_kind(other).to_owned(),
        };
        return Err(format!(
            "could not parse NumericData: json: cannot unmarshal {said} into Go value of type json.Number: invalid syntax"
        ));
    }
    Ok(())
}

/// JSON read as Go's `encoding/json` reads it into a map or a struct : Go's words for the first fault, or for a value
/// which is no object. `null` is an empty object.
pub(super) fn go_unmarshal(bytes: &[u8], into: &str) -> Result<Map<String, Value>, String> {
    if let Some(fault) = go_json_fault(bytes) {
        return Err(fault);
    }
    match serde_json::from_slice::<Value>(bytes) {
        Ok(Value::Object(map)) => Ok(map),
        Ok(Value::Null) => Ok(Map::new()),
        Ok(other) => Err(format!("json: cannot unmarshal {} into Go value of type {into}", go_kind(&other))),
        // What Go reads and serde does not (bytes which are no UTF-8 within a text) : read again as Go would.
        Err(_) => match serde_json::from_str::<Value>(&String::from_utf8_lossy(bytes)) {
            Ok(Value::Object(map)) => Ok(map),
            _ => Ok(Map::new()),
        },
    }
}

/// The kind of a value in Go's words.
pub(super) fn go_kind(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "bool",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}

/// A value as Go's `%v` prints it : `<nil>` when it is not there.
fn go_value(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) => "<nil>".to_owned(),
        Some(Value::String(text)) => text.clone(),
        Some(Value::Number(number)) => number.as_f64().map_or_else(|| number.to_string(), go_float),
        Some(other) => other.to_string(),
    }
}

/// A float as Go's `%v` prints it (`%g`, the shortest digits) : with an exponent when it is below -4 or from 6 on
/// (`1e+06`, `1.5e-05`), else as a decimal (`5`, `123456.7`).
fn go_float(value: f64) -> String {
    let scientific = format!("{value:e}");
    let (mantissa, exponent) = scientific.split_once('e').unwrap_or((scientific.as_str(), "0"));
    let exponent: i32 = exponent.parse().unwrap_or_default();
    if value != 0.0 && !(-4..6).contains(&exponent) {
        let sign = if exponent < 0 { '-' } else { '+' };
        return format!("{mantissa}e{sign}{:02}", exponent.abs());
    }
    format!("{value}")
}

/// Go's `strconv.Quote` of a text.
pub(super) fn go_quote(text: &str) -> String {
    let mut quoted = String::from("\"");
    for character in text.chars() {
        match character {
            '"' => quoted.push_str("\\\""),
            other => quoted.push_str(&go_escape(other)),
        }
    }
    quoted.push('"');
    quoted
}

/// One character as `strconv.Quote` writes it within quotes.
fn go_escape(character: char) -> String {
    match character {
        '\x07' => "\\a".to_owned(),
        '\x08' => "\\b".to_owned(),
        '\x0c' => "\\f".to_owned(),
        '\n' => "\\n".to_owned(),
        '\r' => "\\r".to_owned(),
        '\t' => "\\t".to_owned(),
        '\x0b' => "\\v".to_owned(),
        '\\' => "\\\\".to_owned(),
        other if go_printable(other) => other.to_string(),
        other if u32::from(other) < 0x80 => format!("\\x{:02x}", u32::from(other)),
        other if u32::from(other) <= 0xffff => format!("\\u{:04x}", u32::from(other)),
        other => format!("\\U{:08x}", u32::from(other)),
    }
}

/// Whether Go's `strconv.IsPrint` takes a character : the letters, marks, numbers, punctuation, symbols and the space of
/// ASCII. Up to U+00FF (what a byte of JSON is to Go's scanner) exactly ; above it, the controls and spaces aside.
fn go_printable(character: char) -> bool {
    let code = u32::from(character);
    match code {
        0x20..=0x7e => true,
        0x00..=0x1f | 0x7f..=0xa0 | 0xad => false,
        0xa1..=0xff => true,
        _ => !character.is_control() && !character.is_whitespace(),
    }
}

/// A byte in the words of Go's JSON scanner (`quoteChar`).
fn go_quote_byte(byte: u8) -> String {
    match byte {
        b'\'' => "'\\''".to_owned(),
        b'"' => "'\"'".to_owned(),
        other => format!("'{}'", go_escape(char::from(other))),
    }
}

/// The first fault Go's JSON scanner finds in bytes, in its words, or `None` for JSON.
fn go_json_fault(bytes: &[u8]) -> Option<String> {
    let mut scan = GoScan { bytes, at: 0 };
    scan.top().err()
}

/// Go's JSON scanner (`encoding/json/scanner.go`) : what it accepts, and where and how it says no.
struct GoScan<'a> {
    bytes: &'a [u8],
    at: usize,
}

const END: &str = "unexpected end of JSON input";

impl GoScan<'_> {
    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.at).copied()
    }

    fn spaces(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\r' | b'\n')) {
            self.at += 1;
        }
    }

    fn fault(byte: u8, context: &str) -> String {
        format!("invalid character {} {context}", go_quote_byte(byte))
    }

    fn top(&mut self) -> Result<(), String> {
        self.value()?;
        self.spaces();
        match self.peek() {
            None => Ok(()),
            Some(byte) => Err(Self::fault(byte, "after top-level value")),
        }
    }

    fn value(&mut self) -> Result<(), String> {
        self.spaces();
        match self.peek() {
            None => Err(END.to_owned()),
            Some(b'{') => self.object(),
            Some(b'[') => self.array(),
            Some(b'"') => self.string(),
            Some(b'-' | b'0'..=b'9') => self.number(),
            Some(b't') => self.literal("true"),
            Some(b'f') => self.literal("false"),
            Some(b'n') => self.literal("null"),
            Some(byte) => Err(Self::fault(byte, "looking for beginning of value")),
        }
    }

    fn object(&mut self) -> Result<(), String> {
        self.at += 1;
        self.spaces();
        match self.peek() {
            None => return Err(END.to_owned()),
            Some(b'}') => {
                self.at += 1;
                return Ok(());
            }
            Some(b'"') => {}
            Some(byte) => return Err(Self::fault(byte, "looking for beginning of object key string")),
        }
        loop {
            self.string()?;
            self.spaces();
            match self.peek() {
                None => return Err(END.to_owned()),
                Some(b':') => self.at += 1,
                Some(byte) => return Err(Self::fault(byte, "after object key")),
            }
            self.value()?;
            self.spaces();
            match self.peek() {
                None => return Err(END.to_owned()),
                Some(b',') => {
                    self.at += 1;
                    self.spaces();
                    match self.peek() {
                        None => return Err(END.to_owned()),
                        Some(b'"') => {}
                        Some(byte) => return Err(Self::fault(byte, "looking for beginning of object key string")),
                    }
                }
                Some(b'}') => {
                    self.at += 1;
                    return Ok(());
                }
                Some(byte) => return Err(Self::fault(byte, "after object key:value pair")),
            }
        }
    }

    fn array(&mut self) -> Result<(), String> {
        self.at += 1;
        self.spaces();
        if self.peek() == Some(b']') {
            self.at += 1;
            return Ok(());
        }
        loop {
            self.value()?;
            self.spaces();
            match self.peek() {
                None => return Err(END.to_owned()),
                Some(b',') => self.at += 1,
                Some(b']') => {
                    self.at += 1;
                    return Ok(());
                }
                Some(byte) => return Err(Self::fault(byte, "after array element")),
            }
        }
    }

    fn string(&mut self) -> Result<(), String> {
        self.at += 1;
        loop {
            let byte = self.peek().ok_or(END)?;
            self.at += 1;
            match byte {
                b'"' => return Ok(()),
                b'\\' => {
                    let escaped = self.peek().ok_or(END)?;
                    self.at += 1;
                    match escaped {
                        b'"' | b'\\' | b'/' | b'b' | b'f' | b'n' | b'r' | b't' => {}
                        b'u' => {
                            for _ in 0..4 {
                                let digit = self.peek().ok_or(END)?;
                                self.at += 1;
                                if !digit.is_ascii_hexdigit() {
                                    return Err(Self::fault(digit, "in \\u hexadecimal character escape"));
                                }
                            }
                        }
                        other => return Err(Self::fault(other, "in string escape code")),
                    }
                }
                control if control < 0x20 => return Err(Self::fault(control, "in string literal")),
                _ => {}
            }
        }
    }

    fn digits(&mut self) {
        while matches!(self.peek(), Some(b'0'..=b'9')) {
            self.at += 1;
        }
    }

    fn number(&mut self) -> Result<(), String> {
        if self.peek() == Some(b'-') {
            self.at += 1;
            match self.peek() {
                None => return Err(END.to_owned()),
                Some(b'0'..=b'9') => {}
                Some(byte) => return Err(Self::fault(byte, "in numeric literal")),
            }
        }
        if self.peek() == Some(b'0') {
            self.at += 1;
        } else {
            self.digits();
        }
        if self.peek() == Some(b'.') {
            self.at += 1;
            match self.peek() {
                None => return Err(END.to_owned()),
                Some(b'0'..=b'9') => self.digits(),
                Some(byte) => return Err(Self::fault(byte, "after decimal point in numeric literal")),
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.at += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.at += 1;
            }
            match self.peek() {
                None => return Err(END.to_owned()),
                Some(b'0'..=b'9') => self.digits(),
                Some(byte) => return Err(Self::fault(byte, "in exponent of numeric literal")),
            }
        }
        Ok(())
    }

    fn literal(&mut self, word: &str) -> Result<(), String> {
        self.at += 1;
        for expected in word.bytes().skip(1) {
            let byte = self.peek().ok_or(END)?;
            if byte != expected {
                return Err(format!(
                    "invalid character {} in literal {word} (expecting {})",
                    go_quote_byte(byte),
                    go_quote_byte(expected)
                ));
            }
            self.at += 1;
        }
        Ok(())
    }
}

/// A part of a token as golang-jwt decodes it for Auth : Go's Base64 URL without padding, newlines passed over, any bits
/// after the last byte. Where Go says it fails : `illegal base64 data at input byte <n>`.
fn go_base64(part: &str) -> Result<Vec<u8>, usize> {
    let bytes = part.as_bytes();
    let value = |byte: u8| -> Option<u8> {
        match byte {
            b'A'..=b'Z' => Some(byte - b'A'),
            b'a'..=b'z' => Some(byte - b'a' + 26),
            b'0'..=b'9' => Some(byte - b'0' + 52),
            b'-' => Some(62),
            b'_' => Some(63),
            _ => None,
        }
    };
    let mut decoded = Vec::with_capacity(bytes.len() / 4 * 3 + 2);
    let mut at = 0;
    loop {
        // One quantum : four characters, the last one of a part two or three.
        let mut quantum = [0_u8; 4];
        let mut length = 0;
        while length < 4 {
            let Some(&byte) = bytes.get(at) else {
                match length {
                    0 => return Ok(decoded),
                    1 => return Err(at - 1),
                    _ => break,
                }
            };
            at += 1;
            if let Some(found) = value(byte) {
                quantum[length] = found;
                length += 1;
            } else if byte != b'\n' && byte != b'\r' {
                return Err(at - 1);
            }
        }
        let joined = (u32::from(quantum[0]) << 18)
            | (u32::from(quantum[1]) << 12)
            | (u32::from(quantum[2]) << 6)
            | u32::from(quantum[3]);
        let [_, first, second, third] = joined.to_be_bytes();
        decoded.extend_from_slice(&[first, second, third][..length - 1]);
    }
}

// ───────────────────────────────────────────── Storage

/// The algorithms Storage takes (the `jose` library's, `none` aside).
const JOSE_METHODS: [&str; 13] = [
    "HS256", "HS384", "HS512", "RS256", "RS384", "RS512", "ES256", "ES384", "ES512", "PS256", "PS384", "PS512", "EdDSA",
];

/// Checks a token as Storage does (the `jose` library) : three parts, a header, an algorithm it takes, the key of the
/// token's key id among the published ones (the secret else), the signature, claims which are an object, then `iat`,
/// `nbf` and `exp` without leeway.
///
/// # Errors
///
/// What Storage says (its answer is 400, `statusCode` 403, `AccessDenied`).
pub fn storage(token: &str, keys: &Keys<'_>, now: i64) -> Result<Map<String, Value>, String> {
    let parts: Vec<&str> = token.split('.').collect();
    let [header, payload, signature] = parts[..] else { return Err("Invalid Compact JWS".to_owned()) };
    let header: Value = lenient(header)
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .filter(|header: &Value| header.is_object() || header.is_array())
        .ok_or_else(|| "JWS Protected Header is invalid".to_owned())?;
    let algorithm = header
        .get("alg")
        .and_then(Value::as_str)
        .ok_or_else(|| "JWS \"alg\" (Algorithm) Header Parameter missing or invalid".to_owned())?;
    if !JOSE_METHODS.contains(&algorithm) {
        return Err("\"alg\" (Algorithm) Header Parameter value not allowed".to_owned());
    }
    let bytes = lenient(payload);
    let unchecked = bytes.as_deref().and_then(object_of);
    let key = match header.get("kid") {
        None => Key::Secret(keys.secret),
        Some(Value::String(kid)) => keys
            .all()
            .find(|key| key.kid() == Some(kid.as_str()) && key.fits(algorithm))
            .unwrap_or(Key::Secret(keys.secret)),
        Some(Value::Null) => return Err("Cannot read properties of null (reading 'startsWith')".to_owned()),
        Some(_) => return Err("kid.startsWith is not a function".to_owned()),
    };
    if matches!(key, Key::Secret(_)) && !algorithm.starts_with("HS") {
        return Err(format!(
            "Key for the {algorithm} algorithm must be one of type CryptoKey, KeyObject, or JSON Web Key. Received an instance of Uint8Array"
        ));
    }
    // (White space in it is skipped.)
    let signature = lenient(&signature.split_ascii_whitespace().collect::<String>())
        .ok_or_else(|| "Failed to base64url decode the signature".to_owned())?;
    let signed = token.rsplit_once('.').map_or(token, |(signed, _)| signed);
    if !key.signed(algorithm, signed.as_bytes(), &signature, unchecked.as_ref()) {
        return Err("signature verification failed".to_owned());
    }
    if bytes.is_none() {
        return Err("Failed to base64url decode the payload".to_owned());
    }
    let claims = unchecked.ok_or_else(|| "JWT Claims Set must be a top-level JSON object".to_owned())?;
    let now = now as f64;
    let number = |name: &str| time_claim(&claims, name).map_err(|()| format!("\"{name}\" claim must be a number"));
    number("iat")?;
    if number("nbf")?.is_some_and(|nbf| nbf > now) {
        return Err("\"nbf\" claim timestamp check failed".to_owned());
    }
    if number("exp")?.is_some_and(|exp| exp <= now) {
        return Err("\"exp\" claim timestamp check failed".to_owned());
    }
    Ok(claims)
}

// ───────────────────────────────────────────── Edge Runtime

/// Why the Edge Runtime refused the token of a request to a function with `verify_jwt` on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FunctionRefusal {
    /// Not three parts with a header which names an algorithm.
    Format,
    /// An HS256 token which the secret did not verify, or whose claims are wrong.
    Symmetric,
    /// A token of ES256 or RS256 no published key verified, or whose claims are wrong.
    Asymmetric,
    /// Another algorithm.
    Algorithm(String),
}

impl FunctionRefusal {
    /// The code of the answer (`sb-error-code`).
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            Self::Format => "UNAUTHORIZED_INVALID_JWT_FORMAT",
            Self::Symmetric => "UNAUTHORIZED_JWT",
            Self::Asymmetric => "UNAUTHORIZED_ASYMMETRIC_JWT",
            Self::Algorithm(_) => "UNAUTHORIZED_UNSUPPORTED_TOKEN_ALGORITHM",
        }
    }

    /// Its message.
    #[must_use]
    pub fn message(&self) -> String {
        match self {
            Self::Format => "Invalid JWT format".to_owned(),
            Self::Symmetric | Self::Asymmetric => "Invalid JWT".to_owned(),
            Self::Algorithm(algorithm) => format!("Unsupported JWT algorithm {algorithm}"),
        }
    }
}

/// Checks a token as the Edge Runtime does for a function with `verify_jwt` : three parts and a header which names an
/// algorithm ; HS256 with the secret, ES256 and RS256 with the published key of its key id ; claims which are an object,
/// `nbf` and `exp` without leeway.
///
/// # Errors
///
/// Why, as the Edge Runtime says it ([`FunctionRefusal`]).
pub fn edge_runtime(token: &str, keys: &Keys<'_>, now: i64) -> Result<Map<String, Value>, FunctionRefusal> {
    let parts: Vec<&str> = token.split('.').collect();
    // (An encrypted token has five parts : its header is read all the same, and no key verifies it.)
    let (header, signed) = match parts[..] {
        [header, payload, signature] => (header, Some((payload, signature))),
        [header, _, _, _, _] => (header, None),
        _ => return Err(FunctionRefusal::Format),
    };
    let header = lenient(header).as_deref().and_then(object_of).ok_or(FunctionRefusal::Format)?;
    let algorithm = algorithm_of(&header).ok_or(FunctionRefusal::Format)?;
    let refused = match algorithm {
        "HS256" => FunctionRefusal::Symmetric,
        "ES256" | "RS256" => FunctionRefusal::Asymmetric,
        other => return Err(FunctionRefusal::Algorithm(other.to_owned())),
    };
    let (payload, signature) = signed.ok_or_else(|| refused.clone())?;
    let unchecked = lenient(payload).as_deref().and_then(object_of);
    let kid = header.get("kid").and_then(Value::as_str);
    let candidates: Vec<Key<'_>> = if algorithm == "HS256" {
        vec![Key::Secret(keys.secret)]
    } else {
        keys.all()
            .filter(|key| !matches!(key, Key::Secret(_)) && key.fits(algorithm))
            .filter(|key| kid.is_none_or(|kid| key.kid() == Some(kid)))
            .collect()
    };
    let signature = lenient(signature).ok_or_else(|| refused.clone())?;
    let signed = token.rsplit_once('.').map_or(token, |(signed, _)| signed);
    if !candidates.iter().any(|key| key.signed(algorithm, signed.as_bytes(), &signature, unchecked.as_ref())) {
        return Err(refused);
    }
    let claims = unchecked.ok_or_else(|| refused.clone())?;
    let now = now as f64;
    let nbf = time_claim(&claims, "nbf").map_err(|()| refused.clone())?;
    let exp = time_claim(&claims, "exp").map_err(|()| refused.clone())?;
    if nbf.is_some_and(|nbf| nbf > now) || exp.is_some_and(|exp| exp <= now) {
        return Err(refused);
    }
    Ok(claims)
}

#[cfg(test)]
#[path = "tokens_tests.rs"]
mod tests;
