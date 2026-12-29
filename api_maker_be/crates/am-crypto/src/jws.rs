//! Tokens as Supabase signs and checks them (compact JWS) : HS256 with the project's JWT secret (its legacy keys, the
//! tokens a project signed before), and ES256 with a signing key of P-256 whose public half is published as a JWK
//! (`/auth/v1/.well-known/jwks.json`). `getClaims()` and `@supabase/server` check user tokens with that JWK.
//!
//! The header is written as Supabase Auth writes it : `{"alg":"ES256","kid":"…","typ":"JWT"}`, its keys in the order of
//! their names ; the claims are written in the order they are given.

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use hmac::{Hmac, KeyInit as _, Mac as _};
use ring::rand::SystemRandom;
use ring::rsa::KeyPairComponents as RsaKeyPairComponents;
use ring::signature::{
    ECDSA_P256_SHA256_FIXED, ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair, KeyPair as _, RSA_PKCS1_SHA256, RsaKeyPair,
    RsaPublicKeyComponents, UnparsedPublicKey,
};
use serde_json::{Map, Value, json};
use sha2::Sha256;
use subtle::ConstantTimeEq as _;

/// Why a token was not taken.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Refused {
    /// Not three parts of Base64 with JSON in them.
    #[error("invalid JWT: unable to parse or verify signature, token is malformed")]
    Malformed,
    /// An algorithm, or a key id, no key of the project has.
    #[error("invalid JWT: unable to parse or verify signature, signing method {0} is invalid")]
    Algorithm(String),
    /// The signature is not the one of the key.
    #[error("invalid JWT: unable to parse or verify signature, token signature is invalid")]
    Signature,
    /// `exp` is in the past.
    #[error("invalid JWT: unable to parse or verify signature, token has invalid claims: token is expired")]
    Expired,
}

/// A signing key of P-256 : its id, and the key pair as PKCS#8.
#[derive(Debug)]
pub struct EcKey {
    /// `kid`.
    pub kid: String,
    pair: EcdsaKeyPair,
    pkcs8: Vec<u8>,
}

impl Clone for EcKey {
    fn clone(&self) -> Self {
        // The PKCS#8 of a key which was read once reads again.
        Self::from_pkcs8(&self.kid, &self.pkcs8).unwrap_or_else(|_| unreachable_key())
    }
}

/// A key which can not happen : the PKCS#8 of a key that was read is read again the same way.
#[cold]
fn unreachable_key() -> EcKey {
    // A fresh key rather than a panic : the clone of a key read from the same bytes never fails.
    EcKey::generate("lost").unwrap_or_else(|_| std::process::abort())
}

/// What went wrong with a key.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct KeyError(pub String);

impl EcKey {
    /// A new key with this id.
    ///
    /// # Errors
    ///
    /// When the system gives no randomness.
    pub fn generate(kid: &str) -> Result<Self, KeyError> {
        let random = SystemRandom::new();
        let pkcs8 = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &random)
            .map_err(|_| KeyError("no key of P-256 could be made".to_owned()))?;
        Self::from_pkcs8(kid, pkcs8.as_ref())
    }

    /// The key of a PKCS#8 document.
    ///
    /// # Errors
    ///
    /// When the bytes are no key of P-256.
    pub fn from_pkcs8(kid: &str, pkcs8: &[u8]) -> Result<Self, KeyError> {
        let pair = EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, pkcs8, &SystemRandom::new())
            .map_err(|error| KeyError(format!("the key is no key of P-256 : {error}")))?;
        Ok(Self { kid: kid.to_owned(), pair, pkcs8: pkcs8.to_vec() })
    }

    /// The key of a JWK with its private part (`d`, `x`, `y`), as Supabase's `signing_keys.json` holds it.
    ///
    /// # Errors
    ///
    /// When the JWK is no private key of P-256.
    pub fn from_jwk(jwk: &Value) -> Result<Self, KeyError> {
        let field = |name: &str| -> Result<Vec<u8>, KeyError> {
            let text =
                jwk.get(name).and_then(Value::as_str).ok_or_else(|| KeyError(format!("the JWK has no {name}")))?;
            URL_SAFE_NO_PAD.decode(text).map_err(|_| KeyError(format!("{name} of the JWK is no Base64")))
        };
        if jwk.get("crv").and_then(Value::as_str) != Some("P-256") {
            return Err(KeyError("the JWK is no key of P-256".to_owned()));
        }
        let (d, x, y) = (field("d")?, field("x")?, field("y")?);
        let mut public = Vec::with_capacity(65);
        public.push(4);
        public.extend_from_slice(&x);
        public.extend_from_slice(&y);
        let pair = EcdsaKeyPair::from_private_key_and_public_key(
            &ECDSA_P256_SHA256_FIXED_SIGNING,
            &d,
            &public,
            &SystemRandom::new(),
        )
        .map_err(|error| KeyError(format!("the JWK is no key of P-256 : {error}")))?;
        let kid = jwk.get("kid").and_then(Value::as_str).unwrap_or_default().to_owned();
        // No PKCS#8 of it : a clone reads the JWK again.
        let pkcs8 = pkcs8_of(&d, &public);
        Ok(Self { kid, pair, pkcs8 })
    }

    /// The PKCS#8 document of the key, to keep it.
    #[must_use]
    pub fn pkcs8(&self) -> &[u8] {
        &self.pkcs8
    }

    /// The public half as a JWK, as Supabase publishes it.
    #[must_use]
    pub fn public_jwk(&self) -> Value {
        let public = self.pair.public_key().as_ref();
        let (x, y) = public.get(1..33).zip(public.get(33..65)).unwrap_or((&[], &[]));
        json!({
            "alg": "ES256",
            "crv": "P-256",
            "ext": true,
            "key_ops": ["verify"],
            "kid": self.kid,
            "kty": "EC",
            "use": "sig",
            "x": URL_SAFE_NO_PAD.encode(x),
            "y": URL_SAFE_NO_PAD.encode(y),
        })
    }

    /// The public key as its 65 bytes (`04 ‖ x ‖ y`).
    #[must_use]
    pub fn public_bytes(&self) -> Vec<u8> {
        self.pair.public_key().as_ref().to_vec()
    }
}

/// A new signing key as a JWK with its private parts, as `supabase gen signing-key` writes it. `algorithm` : `ES256` (a key of
/// P-256), or `RS256` (a key of RSA of 2048 bits).
///
/// # Errors
///
/// When the algorithm is another one, or the system gives no randomness.
pub fn new_private_jwk(algorithm: &str, kid: &str) -> Result<Value, KeyError> {
    let text = |bytes: &[u8]| URL_SAFE_NO_PAD.encode(bytes);
    match algorithm {
        "ES256" => {
            let key = EcKey::generate(kid)?;
            // (The scalar stands behind the fixed beginning of the document : [`pkcs8_of`].)
            let (d, public) = (key.pkcs8.get(36..68).unwrap_or_default(), key.public_jwk());
            Ok(json!({
                "kty": "EC", "kid": kid, "use": "sig", "key_ops": ["sign", "verify"], "alg": algorithm, "ext": true,
                "d": text(d), "crv": "P-256", "x": public["x"], "y": public["y"],
            }))
        }
        "RS256" => {
            use rsa::traits::{PrivateKeyParts as _, PublicKeyParts as _};
            use rsa::{BoxedUint, PrivateKey};
            let failed = || KeyError("no key of RSA could be made".to_owned());
            let key = PrivateKey::new(&mut getrandom::SysRng, 2048).map_err(|_| failed())?;
            // (A part of a key has the length of the modulus, or of a prime, whatever its first bytes are.)
            let part = |number: Option<&BoxedUint>, length: usize| {
                let bytes = number.ok_or_else(failed)?.to_be_bytes();
                let zeros = bytes.len().saturating_sub(length);
                bytes.get(zeros..).map(text).ok_or_else(failed)
            };
            let (whole, half) = (key.size(), key.size() / 2);
            let [p, q] = key.primes() else { return Err(failed()) };
            Ok(json!({
                "kty": "RSA", "kid": kid, "use": "sig", "key_ops": ["sign", "verify"], "alg": algorithm, "ext": true,
                "n": text(&key.n_bytes()), "e": text(&key.e_bytes()), "d": part(Some(key.d()), whole)?,
                "p": part(Some(p.as_ref()), half)?, "q": part(Some(q.as_ref()), half)?,
                "dp": part(key.dp(), half)?, "dq": part(key.dq(), half)?,
                "qi": part(key.crt_coefficient().as_ref(), half)?,
            }))
        }
        other => Err(KeyError(format!("{other} : a signing key is of ES256 or RS256"))),
    }
}

/// A PKCS#8 document of a key of P-256 from its private scalar and its public point (RFC 5915 inside RFC 5208), as
/// ring reads it.
fn pkcs8_of(private: &[u8], public: &[u8]) -> Vec<u8> {
    // The fixed parts of a PKCS#8 document of P-256, as ring writes them.
    const PREFIX: [u8; 36] = [
        0x30, 0x81, 0x87, 0x02, 0x01, 0x00, 0x30, 0x13, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06,
        0x08, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07, 0x04, 0x6d, 0x30, 0x6b, 0x02, 0x01, 0x01, 0x04, 0x20,
    ];
    const MIDDLE: [u8; 5] = [0xa1, 0x44, 0x03, 0x42, 0x00];
    let mut document = Vec::with_capacity(138);
    document.extend_from_slice(&PREFIX);
    document.extend_from_slice(private);
    document.extend_from_slice(&MIDDLE);
    document.extend_from_slice(public);
    document
}

/// A signing key of RSA (RS256) : its id, and its key pair.
#[derive(Debug, Clone)]
pub struct RsaKey {
    /// `kid`.
    pub kid: String,
    pair: std::sync::Arc<RsaKeyPair>,
    /// The modulus and the exponent, as its JWK writes them.
    public: (String, String),
}

impl RsaKey {
    /// The key of a JWK with its private parts, as `supabase gen signing-key --algorithm RS256` writes it.
    ///
    /// # Errors
    ///
    /// When the JWK is no private key of RSA.
    pub fn from_jwk(jwk: &Value) -> Result<Self, KeyError> {
        let text = |name: &str| {
            jwk.get(name).and_then(Value::as_str).ok_or_else(|| KeyError(format!("the JWK has no {name}")))
        };
        let field = |name: &str| {
            URL_SAFE_NO_PAD.decode(text(name)?).map_err(|_| KeyError(format!("{name} of the JWK is no Base64")))
        };
        let (n, e, d, p, q) = (field("n")?, field("e")?, field("d")?, field("p")?, field("q")?);
        let (dp, dq, qi) = (field("dp")?, field("dq")?, field("qi")?);
        let parts = RsaKeyPairComponents {
            public_key: RsaPublicKeyComponents { n: &n, e: &e },
            d: &d,
            p: &p,
            q: &q,
            dP: &dp,
            dQ: &dq,
            qInv: &qi,
        };
        let pair = RsaKeyPair::from_components(&parts)
            .map_err(|error| KeyError(format!("the JWK is no key of RSA : {error}")))?;
        let kid = jwk.get("kid").and_then(Value::as_str).unwrap_or_default().to_owned();
        Ok(Self { kid, pair: std::sync::Arc::new(pair), public: (text("n")?.to_owned(), text("e")?.to_owned()) })
    }
}

/// A key user tokens are signed with.
#[derive(Debug, Clone)]
#[expect(clippy::large_enum_variant, reason = "a project has one, or a few")]
pub enum SigningKey {
    /// ES256.
    Ec(EcKey),
    /// RS256.
    Rsa(RsaKey),
}

impl SigningKey {
    /// The key of a JWK with its private part.
    ///
    /// # Errors
    ///
    /// When it is no private key of P-256 or RSA.
    pub fn from_jwk(jwk: &Value) -> Result<Self, KeyError> {
        if jwk.get("kty").and_then(Value::as_str) == Some("RSA") {
            return RsaKey::from_jwk(jwk).map(Self::Rsa);
        }
        EcKey::from_jwk(jwk).map(Self::Ec)
    }

    /// Its id.
    #[must_use]
    pub fn kid(&self) -> &str {
        match self {
            Self::Ec(key) => &key.kid,
            Self::Rsa(key) => &key.kid,
        }
    }

    /// Its public half as a JWK, as Supabase publishes it.
    #[must_use]
    pub fn public_jwk(&self) -> Value {
        match self {
            Self::Ec(key) => key.public_jwk(),
            Self::Rsa(key) => json!({
                "alg": "RS256",
                "e": key.public.1,
                "ext": true,
                "key_ops": ["verify"],
                "kid": key.kid,
                "kty": "RSA",
                "n": key.public.0,
                "use": "sig",
            }),
        }
    }

    /// Signs claims.
    ///
    /// # Errors
    ///
    /// When the system gives no randomness for the signature.
    pub fn sign(&self, claims: &Map<String, Value>) -> Result<String, KeyError> {
        let key = match self {
            Self::Ec(key) => return sign_es256(claims, key),
            Self::Rsa(key) => key,
        };
        let header = json!({ "alg": "RS256", "kid": key.kid, "typ": "JWT" });
        let payload = Value::Object(claims.clone()).to_string();
        let input = format!("{}.{}", URL_SAFE_NO_PAD.encode(header.to_string()), URL_SAFE_NO_PAD.encode(payload));
        let mut signature = vec![0; key.pair.public().modulus_len()];
        key.pair
            .sign(&RSA_PKCS1_SHA256, &SystemRandom::new(), input.as_bytes(), &mut signature)
            .map_err(|_| KeyError("the token could not be signed".to_owned()))?;
        Ok(format!("{input}.{}", URL_SAFE_NO_PAD.encode(signature)))
    }
}

/// The keys a token may be checked with.
#[derive(Debug, Default)]
pub struct Keys<'a> {
    /// The JWT secret, for HS256.
    pub secret: Option<&'a [u8]>,
    /// The public keys of P-256 by their ids : `(kid, 65 bytes)`.
    pub public: Vec<(&'a str, &'a [u8])>,
}

/// Signs claims with HS256.
#[must_use]
pub fn sign_hs256(claims: &Map<String, Value>, secret: &[u8]) -> String {
    let header = URL_SAFE_NO_PAD.encode(br#"{"alg":"HS256","typ":"JWT"}"#);
    let payload = URL_SAFE_NO_PAD.encode(Value::Object(claims.clone()).to_string());
    let input = format!("{header}.{payload}");
    format!("{input}.{}", URL_SAFE_NO_PAD.encode(hmac_sha256(secret, input.as_bytes())))
}

/// Signs claims with ES256 and a key.
///
/// # Errors
///
/// When the system gives no randomness for the signature.
pub fn sign_es256(claims: &Map<String, Value>, key: &EcKey) -> Result<String, KeyError> {
    let header = json!({ "alg": "ES256", "kid": key.kid, "typ": "JWT" });
    let header = URL_SAFE_NO_PAD.encode(header.to_string());
    let payload = URL_SAFE_NO_PAD.encode(Value::Object(claims.clone()).to_string());
    let input = format!("{header}.{payload}");
    let signature = key
        .pair
        .sign(&SystemRandom::new(), input.as_bytes())
        .map_err(|_| KeyError("the token could not be signed".to_owned()))?;
    Ok(format!("{input}.{}", URL_SAFE_NO_PAD.encode(signature.as_ref())))
}

fn hmac_sha256(secret: &[u8], input: &[u8]) -> Vec<u8> {
    // HMAC takes keys of any length.
    Hmac::<Sha256>::new_from_slice(secret)
        .map(|mut mac| {
            mac.update(input);
            mac.finalize().into_bytes().to_vec()
        })
        .unwrap_or_default()
}

/// The header and the claims of a token, read without checking it.
#[must_use]
pub fn read_unchecked(token: &str) -> Option<(Map<String, Value>, Map<String, Value>)> {
    let mut parts = token.split('.');
    let (header, payload, _signature) = (parts.next()?, parts.next()?, parts.next()?);
    if parts.next().is_some() {
        return None;
    }
    let decode = |part: &str| -> Option<Map<String, Value>> {
        let bytes = URL_SAFE_NO_PAD.decode(part.trim_end_matches('=')).ok()?;
        match serde_json::from_slice(&bytes).ok()? {
            Value::Object(map) => Some(map),
            _ => None,
        }
    };
    Some((decode(header)?, decode(payload)?))
}

/// Checks a token : its signature with one of the keys (HS256 with the secret, ES256 with the key of its `kid`, or
/// any key when it names none), and that it has not expired at `now` (seconds). Gives its claims.
///
/// # Errors
///
/// [`Refused`] says why.
pub fn verify(token: &str, keys: &Keys<'_>, now: i64) -> Result<Map<String, Value>, Refused> {
    let (header, claims) = read_unchecked(token).ok_or(Refused::Malformed)?;
    let Some((input, signature)) = token.rsplit_once('.') else { return Err(Refused::Malformed) };
    let signature = URL_SAFE_NO_PAD.decode(signature).map_err(|_| Refused::Malformed)?;
    let algorithm = header.get("alg").and_then(Value::as_str).unwrap_or_default();
    match algorithm {
        "HS256" => {
            let secret = keys
                .secret
                .filter(|secret| !secret.is_empty())
                .ok_or_else(|| Refused::Algorithm(algorithm.to_owned()))?;
            let expected = hmac_sha256(secret, input.as_bytes());
            if !bool::from(expected.as_slice().ct_eq(signature.as_slice())) {
                return Err(Refused::Signature);
            }
        }
        "ES256" => {
            let kid = header.get("kid").and_then(Value::as_str);
            let candidates: Vec<&[u8]> = keys
                .public
                .iter()
                .filter(|(id, _)| kid.is_none_or(|kid| kid == *id))
                .map(|(_, bytes)| *bytes)
                .collect();
            if candidates.is_empty() {
                return Err(Refused::Algorithm(algorithm.to_owned()));
            }
            let good = candidates.iter().any(|public| {
                UnparsedPublicKey::new(&ECDSA_P256_SHA256_FIXED, public).verify(input.as_bytes(), &signature).is_ok()
            });
            if !good {
                return Err(Refused::Signature);
            }
        }
        other => return Err(Refused::Algorithm(other.to_owned())),
    }
    if let Some(expires) = claims.get("exp").and_then(Value::as_f64)
        && expires <= now as f64
    {
        return Err(Refused::Expired);
    }
    Ok(claims)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn claims(value: Value) -> Map<String, Value> {
        match value {
            Value::Object(map) => map,
            _ => Map::new(),
        }
    }

    /// The legacy anon key of a local Supabase (CLI 3.6) : HS256 with the JWT secret of its local projects.
    #[test]
    fn the_legacy_keys_of_a_local_supabase_are_made_byte_for_byte() {
        let secret = b"super-secret-jwt-token-with-at-least-32-characters-long";
        let anon = sign_hs256(&claims(json!({ "iss": "supabase-demo", "role": "anon", "exp": 1_983_812_996 })), secret);
        assert_eq!(
            anon,
            "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.eyJpc3MiOiJzdXBhYmFzZS1kZW1vIiwicm9sZSI6ImFub24iLCJleHAiOjE5ODM4MTI5OTZ9.CRXP1A7WOeoJeXxjNni43kdQwgnWNReilDMblYTn_I0"
        );
        let checked = verify(&anon, &Keys { secret: Some(secret), public: Vec::new() }, 1_800_000_000).expect("taken");
        assert_eq!(checked.get("role"), Some(&json!("anon")));
        assert_eq!(
            verify(&anon, &Keys { secret: Some(b"another secret"), public: Vec::new() }, 0),
            Err(Refused::Signature)
        );
        assert_eq!(
            verify(&anon, &Keys { secret: Some(secret), public: Vec::new() }, 1_983_812_996),
            Err(Refused::Expired)
        );
    }

    #[test]
    fn a_new_signing_key_signs_what_its_public_half_checks() {
        for (algorithm, names) in [
            ("ES256", "alg crv d ext key_ops kid kty use x y"),
            ("RS256", "alg d dp dq e ext key_ops kid kty n p q qi use"),
        ] {
            let jwk = new_private_jwk(algorithm, "k1").expect("a key");
            // (The names `supabase gen signing-key` of the command line 3.6 writes.)
            let mut written: Vec<&str> = jwk.as_object().expect("an object").keys().map(String::as_str).collect();
            written.sort_unstable();
            assert_eq!(written.join(" "), names);
            let key = SigningKey::from_jwk(&jwk).expect("it is read again");
            assert_eq!(key.kid(), "k1");
            let token = key.sign(&claims(json!({ "sub": "u1", "exp": 2_000_000_000 }))).expect("signed");
            assert_eq!(read_unchecked(&token).expect("read").0.get("alg"), Some(&json!(algorithm)));
            assert_ne!(new_private_jwk(algorithm, "k1").expect("another key")["d"], jwk["d"]);
            assert_eq!(token.rsplit('.').next().map(str::len), Some(if algorithm == "ES256" { 86 } else { 342 }));
            if let SigningKey::Ec(key) = &key {
                let public = key.public_bytes();
                let keys = Keys { secret: None, public: vec![("k1", public.as_slice())] };
                assert!(verify(&token, &keys, 1_900_000_000).is_ok());
            }
        }
        assert!(new_private_jwk("HS256", "k1").is_err());
    }

    #[test]
    fn user_tokens_are_signed_with_p256_and_checked_with_the_published_key() {
        let key = EcKey::generate("k1").expect("a key");
        let token = sign_es256(&claims(json!({ "sub": "u1", "role": "authenticated", "exp": 2_000_000_000 })), &key)
            .expect("signed");
        let (header, _) = read_unchecked(&token).expect("read");
        assert_eq!(Value::Object(header).to_string(), r#"{"alg":"ES256","kid":"k1","typ":"JWT"}"#);
        let public = key.public_bytes();
        let keys = Keys { secret: None, public: vec![("k1", public.as_slice())] };
        assert_eq!(verify(&token, &keys, 1_900_000_000).expect("taken").get("sub"), Some(&json!("u1")));
        // Another key, or a token changed on the way, is refused.
        let other = EcKey::generate("k1").expect("a key");
        let other_public = other.public_bytes();
        assert_eq!(
            verify(&token, &Keys { secret: None, public: vec![("k1", other_public.as_slice())] }, 0),
            Err(Refused::Signature)
        );
        let tampered = format!("{token}x");
        assert!(verify(&tampered, &keys, 0).is_err());
        // An HS256 token is not taken where there is no secret.
        let hs = sign_hs256(&claims(json!({ "role": "anon" })), b"s");
        assert_eq!(verify(&hs, &keys, 0), Err(Refused::Algorithm("HS256".to_owned())));
    }

    #[test]
    fn a_key_is_kept_and_read_again() {
        let key = EcKey::generate("kept").expect("a key");
        let again = EcKey::from_pkcs8("kept", key.pkcs8()).expect("read again");
        assert_eq!(again.public_jwk(), key.public_jwk());
        let jwk = key.public_jwk();
        assert_eq!(jwk["kty"], "EC");
        assert_eq!(jwk["alg"], "ES256");
        assert_eq!(URL_SAFE_NO_PAD.decode(jwk["x"].as_str().unwrap_or_default()).map(|x| x.len()), Ok(32));
        let cloned = key.clone();
        assert_eq!(cloned.public_bytes(), key.public_bytes());
    }

    #[test]
    fn a_private_jwk_of_supabase_is_read() {
        let key = EcKey::generate("from-jwk").expect("a key");
        // The private scalar is the 32 bytes after the fixed prefix of ring's PKCS#8.
        let d = &key.pkcs8()[36..68];
        let mut jwk = key.public_jwk();
        jwk["d"] = json!(URL_SAFE_NO_PAD.encode(d));
        let read = EcKey::from_jwk(&jwk).expect("read");
        assert_eq!(read.kid, "from-jwk");
        assert_eq!(read.public_bytes(), key.public_bytes());
        let token = sign_es256(&Map::new(), &read).expect("signed");
        let public = key.public_bytes();
        assert!(verify(&token, &Keys { secret: None, public: vec![("from-jwk", public.as_slice())] }, 0).is_ok());
        assert!(EcKey::from_jwk(&json!({ "crv": "P-384" })).is_err());
    }
}
