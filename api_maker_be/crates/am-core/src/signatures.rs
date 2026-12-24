//! `g.sys.system.verifySignature` : whether the caller of a public API knows the secret it shares with the account. A
//! payment provider, a marketplace or an installed program can send no token of API Maker : it signs what it sends
//! (an HMAC of the body), or it sends a key only the two know.
//!
//! The comparison takes as long for a wrong signature as for a right one, so nobody finds the right one letter by letter.
//! What the caller sends never makes an error : a signature which is not there, not readable or too old is a wrong one.
//! What the code gives wrong does (no secret, no payload), as a check which silently lets everybody in is the worst of
//! all. The call needs no server and no Redis : it is answered where the code runs.

use std::time::Duration;

use bson::Bson;
use hmac::{Hmac, KeyInit as _, Mac as _};
use sha1::Sha1;
use sha2::{Digest as _, Sha256, Sha512};

use am_value::js::value::{as_number, to_text};

/// The call of `g.sys` : no system API answers it over HTTP, only code makes it.
pub const VERIFY: &str = "system.verifySignature";

/// How old a signature may be when the code gives its time and says nothing more.
const DEFAULT_TOLERANCE: f64 = 300.0;
/// The longest signature which is read, in bytes : a header with the signatures of several keys.
const LONGEST_SIGNATURE: usize = 8 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Algorithm {
    Sha1,
    Sha256,
    Sha512,
}

impl Algorithm {
    fn named(name: &str) -> Option<Self> {
        match name.to_ascii_lowercase().replace('-', "").as_str() {
            "sha1" | "hmacsha1" => Some(Self::Sha1),
            "sha256" | "hmacsha256" => Some(Self::Sha256),
            "sha512" | "hmacsha512" => Some(Self::Sha512),
            _ => None,
        }
    }

    fn sign(self, secret: &[u8], payload: &[u8]) -> Vec<u8> {
        macro_rules! sign {
            ($hash:ty) => {{
                let Ok(mut mac) = Hmac::<$hash>::new_from_slice(secret) else { return Vec::new() };
                mac.update(payload);
                mac.finalize().into_bytes().to_vec()
            }};
        }
        match self {
            Self::Sha1 => sign!(Sha1),
            Self::Sha256 => sign!(Sha256),
            Self::Sha512 => sign!(Sha512),
        }
    }
}

/// When a signature was made, as the caller says it.
#[derive(Debug, Clone, Copy, PartialEq)]
enum SignedAt {
    /// The code asks for no time.
    NotAsked,
    /// The caller sent none, or none which can be read.
    Unknown,
    /// In milliseconds since 1970.
    At(f64),
}

/// What the code asks for.
#[derive(Debug, Clone, PartialEq)]
pub struct Asked {
    secret: String,
    /// What the caller signed. None : the signature is the secret itself, a shared key.
    payload: Option<Vec<u8>>,
    signature: String,
    algorithm: Algorithm,
    signed_at: SignedAt,
    tolerance: Duration,
}

/// A text the code gave.
fn text_at(asked: &bson::Document, name: &str) -> Option<String> {
    match asked.get(name)? {
        Bson::String(text) => Some(text.clone()),
        // A key which was kept as a number.
        number @ (Bson::Int32(_) | Bson::Int64(_) | Bson::Double(_)) => Some(to_text(number)),
        _ => None,
    }
}

fn millis_of(given: &Bson) -> SignedAt {
    // Seconds until the year 5138, milliseconds since 1973.
    let of_number = |number: f64| {
        let millis = if number.abs() < 1e11 { number * 1000.0 } else { number };
        if millis.is_finite() { SignedAt::At(millis) } else { SignedAt::Unknown }
    };
    match given {
        Bson::DateTime(date) => {
            #[expect(clippy::cast_precision_loss, reason = "the milliseconds of a date are far below 2^53")]
            let millis = date.timestamp_millis() as f64;
            SignedAt::At(millis)
        }
        Bson::String(text) => {
            let text = text.trim();
            if let Ok(number) = text.parse::<f64>() {
                return of_number(number);
            }
            let date =
                chrono::DateTime::parse_from_rfc3339(text).or_else(|_| chrono::DateTime::parse_from_rfc2822(text));
            #[expect(clippy::cast_precision_loss, reason = "the milliseconds of a date are far below 2^53")]
            date.map_or(SignedAt::Unknown, |date| SignedAt::At(date.timestamp_millis() as f64))
        }
        Bson::Int32(_) | Bson::Int64(_) | Bson::Double(_) => of_number(as_number(given).unwrap_or(f64::NAN)),
        _ => SignedAt::Unknown,
    }
}

impl Asked {
    /// What the code gave the call.
    ///
    /// # Errors
    ///
    /// What is wrong in it, in words : no secret, no payload though the code names one, an unknown hash.
    pub fn of(asked: &Bson) -> Result<Self, String> {
        let Bson::Document(asked) = asked else {
            return Err("verifySignature takes an object : { secret, payload, signature }.".to_owned());
        };
        let Some(secret) = text_at(asked, "secret").filter(|secret| !secret.is_empty()) else {
            return Err("verifySignature needs the secret you share with the caller, and got none : with an empty secret everybody could sign.".to_owned());
        };
        let encoding = match asked.get("payloadEncoding") {
            None | Some(Bson::Null | Bson::Undefined) => "utf8".to_owned(),
            Some(given) => to_text(given).to_ascii_lowercase(),
        };
        let payload = match asked.get("payload") {
            // Not named at all : the signature is a shared key.
            None => None,
            Some(Bson::String(text)) if encoding == "base64" => {
                Some(base64_of(text).ok_or_else(|| "The payload of verifySignature is no Base64.".to_owned())?)
            }
            Some(Bson::String(text)) if encoding == "utf8" || encoding == "utf-8" => Some(text.clone().into_bytes()),
            Some(Bson::Binary(bytes)) => Some(bytes.bytes.clone()),
            Some(Bson::String(_)) => {
                return Err(format!("payloadEncoding of verifySignature is 'utf8' or 'base64', not '{encoding}'."));
            }
            Some(_) => {
                return Err("The payload of verifySignature is no text. To sign the body as it came, set keepRawBody: true in the settings of the API and give g.req.rawBody with payloadEncoding: 'base64'.".to_owned());
            }
        };
        let algorithm = match asked.get("algorithm") {
            None | Some(Bson::Null | Bson::Undefined) => Algorithm::Sha256,
            Some(given) => Algorithm::named(&to_text(given))
                .ok_or_else(|| "The algorithm of verifySignature is 'sha256', 'sha1' or 'sha512'.".to_owned())?,
        };
        let tolerance = match asked.get("toleranceSeconds") {
            None | Some(Bson::Null | Bson::Undefined) => DEFAULT_TOLERANCE,
            Some(given) => as_number(given).unwrap_or(f64::NAN),
        };
        if !tolerance.is_finite() || !(0.0..=1e9).contains(&tolerance) {
            return Err("toleranceSeconds of verifySignature is a number of seconds, 0 or more.".to_owned());
        }
        Ok(Self {
            secret,
            payload,
            signature: text_at(asked, "signature").unwrap_or_default(),
            algorithm,
            // Named by the code, and sent by the caller or not : a time which is not there is a wrong one.
            signed_at: asked.get("timestamp").map_or(SignedAt::NotAsked, millis_of),
            tolerance: Duration::from_secs_f64(tolerance),
        })
    }

    /// Whether the signature is the one the secret makes, and not too old at `now` (milliseconds since 1970).
    #[must_use]
    pub fn holds(&self, now: i64) -> bool {
        let in_time = match self.signed_at {
            SignedAt::NotAsked => true,
            SignedAt::Unknown => false,
            #[expect(clippy::cast_precision_loss, reason = "the milliseconds of a date are far below 2^53")]
            SignedAt::At(signed) => ((now as f64) - signed).abs() <= self.tolerance.as_secs_f64() * 1000.0,
        };
        if self.signature.is_empty() || self.signature.len() > LONGEST_SIGNATURE {
            return false;
        }
        let right = match &self.payload {
            // Two hashes of one length : not even the length of the key is told by the time.
            None => equal(&Sha256::digest(self.signature.as_bytes()), &Sha256::digest(self.secret.as_bytes())),
            Some(payload) => {
                let expected = self.algorithm.sign(self.secret.as_bytes(), payload);
                !expected.is_empty()
                    && candidates(&self.signature, expected.len())
                        .iter()
                        .fold(false, |found, candidate| equal(candidate, &expected) | found)
            }
        };
        right && in_time
    }
}

/// Whether two texts are the same, in a time which says nothing of where they differ.
fn equal(left: &[u8], right: &[u8]) -> bool {
    bool::from(subtle::ConstantTimeEq::ct_eq(left, right))
}

/// The bytes of a Base64, of either alphabet, with its padding or without.
fn base64_of(text: &str) -> Option<Vec<u8>> {
    use base64::Engine as _;
    use base64::engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig};
    const READS: GeneralPurpose = GeneralPurpose::new(
        &base64::alphabet::STANDARD,
        GeneralPurposeConfig::new().with_decode_padding_mode(DecodePaddingMode::Indifferent),
    );
    READS.decode(text.replace('-', "+").replace('_', "/")).ok()
}

/// The signatures a header holds, `length` bytes each : `<hex>`, `sha256=<hex>`, `t=1700000000,v1=<hex>,v1=<hex>`,
/// `v1,<Base64> v1,<Base64>`, in hex or in Base64.
fn candidates(signature: &str, length: usize) -> Vec<Vec<u8>> {
    let mut found = Vec::new();
    for part in signature.split(|letter: char| letter.is_whitespace() || matches!(letter, ',' | ';')) {
        let part = part.trim_matches('"');
        // After its name, and whole : the `=` may be the end of a Base64.
        for text in [Some(part), part.split_once('=').map(|(_, value)| value.trim_matches('"'))].into_iter().flatten() {
            let bytes = if text.len() == 2 * length { hex::decode(text).ok() } else { None };
            let bytes = bytes.or_else(|| base64_of(text)).filter(|bytes| bytes.len() == length);
            found.extend(bytes);
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use bson::{bson, doc};

    use super::*;

    const NOW: i64 = 1_790_000_000_000;

    fn holds(asked: &Bson) -> bool {
        Asked::of(asked).expect("asked").holds(NOW)
    }

    fn refused(asked: &Bson) -> String {
        Asked::of(asked).expect_err("an error for the code")
    }

    /// The example of the documentation of GitHub, and the same signature in every form callers send it.
    #[test]
    fn a_signature_is_right_in_every_form() {
        const HEX: &str = "757107ea0eb2509fc211221cce984b8a37570b6d7586c22c46f4379c8b043e17";
        const BASE64: &str = "dXEH6g6yUJ/CESIczphLijdXC211hsIsRvQ3nIsEPhc=";
        let asked = |signature: &str| bson!({ "secret": "It's a Secret to Everybody", "payload": "Hello, World!", "signature": signature });
        for signature in [
            HEX.to_owned(),
            HEX.to_uppercase(),
            format!("sha256={HEX}"),
            BASE64.to_owned(),
            BASE64.trim_end_matches('=').to_owned(),
            BASE64.replace('/', "_"),
            format!("v1,{BASE64}"),
            format!("v1,AAAA v1,{BASE64}"),
            format!("t=1790000000,v1={},v1={HEX}", "0".repeat(64)),
            format!("keyId=\"a\", signature=\"{BASE64}\""),
        ] {
            assert!(holds(&asked(&signature)), "{signature}");
        }
        for signature in [
            String::new(),
            "0".repeat(64),
            HEX[..62].to_owned(),
            format!("{HEX}00"),
            "sha256=".to_owned(),
            "=".repeat(9000),
            format!("{}8", &HEX[..63]),
        ] {
            assert!(!holds(&asked(&signature)), "{signature}");
        }
        // The payload in Base64 : `g.req.rawBody`.
        assert!(holds(
            &bson!({ "secret": "It's a Secret to Everybody", "payload": "SGVsbG8sIFdvcmxkIQ==", "payloadEncoding": "base64", "signature": HEX })
        ));
        assert!(!holds(
            &bson!({ "secret": "It's a Secret to Everybody!", "payload": "Hello, World!", "signature": HEX })
        ));
        assert!(!holds(
            &bson!({ "secret": "It's a Secret to Everybody", "payload": "Hello, World", "signature": HEX })
        ));
        // The caller sent no header : a wrong signature, no error.
        for nothing in [Bson::Null, Bson::Undefined, Bson::Boolean(true), bson!(["x"])] {
            assert!(!holds(&bson!({ "secret": "s", "payload": "p", "signature": nothing })));
        }
        assert!(!holds(&bson!({ "secret": "s", "payload": "p" })));
    }

    /// RFC 2202 and RFC 4231, the second test of each.
    #[test]
    fn the_hash_can_be_chosen() {
        for (algorithm, signature) in [
            ("sha1", "effcdf6ae5eb2fa2d27416d5f184df9c259a7c79"),
            ("SHA-256", "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"),
            (
                "sha512",
                "164b7a7bfcf819e2e395fbe73b56e0a387bd64222e831fd610270cd7ea2505549758bf75c05a994a6d034f65f8f0e6fdcaeab1a34d4a6b4b636e070a38bce737",
            ),
        ] {
            let asked = bson!({ "secret": "Jefe", "payload": "what do ya want for nothing?", "signature": signature, "algorithm": algorithm });
            assert!(holds(&asked), "{algorithm}");
        }
        assert!(
            refused(&bson!({ "secret": "s", "payload": "p", "signature": "x", "algorithm": "md5" }))
                .contains("'sha256', 'sha1' or 'sha512'")
        );
    }

    /// Without a payload the signature is the key itself.
    #[test]
    fn a_shared_key_is_compared_whole() {
        assert!(holds(&bson!({ "secret": "k3y", "signature": "k3y" })));
        for wrong in ["", "k3", "k3y ", "K3Y", "k3yk3y"] {
            assert!(!holds(&bson!({ "secret": "k3y", "signature": wrong })), "{wrong}");
        }
    }

    /// The time counts when the code names it : one the caller did not send, or which can not be read, is a wrong one.
    #[test]
    fn a_signature_counts_for_a_while() {
        let asked = |timestamp: Bson, tolerance: Option<i32>| {
            let mut asked = doc! { "secret": "k", "signature": "k", "timestamp": timestamp };
            if let Some(tolerance) = tolerance {
                asked.insert("toleranceSeconds", tolerance);
            }
            holds(&Bson::Document(asked))
        };
        for now in [
            bson!("1790000000"),
            bson!(1_790_000_000_i64),
            bson!("1790000000000"),
            bson!(1_790_000_299_000_i64),
            bson!("2026-09-21T14:13:20Z"),
            bson!("Mon, 21 Sep 2026 14:13:20 +0000"),
            Bson::DateTime(bson::DateTime::from_millis(NOW)),
        ] {
            assert!(asked(now.clone(), None), "{now}");
        }
        for wrong in [
            bson!("1789999699"),
            bson!("1790000301"),
            bson!("soon"),
            bson!(""),
            Bson::Null,
            Bson::Undefined,
            bson!({}),
            Bson::Double(f64::NAN),
        ] {
            assert!(!asked(wrong.clone(), None), "{wrong}");
        }
        assert!(asked(bson!("1789999000"), Some(1000)) && !asked(bson!("1789999000"), Some(999)));
    }

    /// What the code gives wrong is an error : a check which is silently none would let everybody in.
    #[test]
    fn a_check_without_a_secret_is_an_error() {
        for secret in [bson!(""), Bson::Null, Bson::Undefined, bson!({ "key": "x" })] {
            assert!(
                refused(&bson!({ "secret": secret, "payload": "p", "signature": "x" })).contains("needs the secret")
            );
        }
        assert!(refused(&bson!({ "payload": "p", "signature": "x" })).contains("needs the secret"));
        assert!(refused(&bson!("x")).contains("takes an object"));
        // `g.req.rawBody` of an API which does not keep it : never taken for a shared key.
        for payload in [Bson::Undefined, Bson::Null, bson!({ "a": 1 })] {
            assert!(
                refused(&bson!({ "secret": "s", "payload": payload, "signature": "s" })).contains("keepRawBody: true")
            );
        }
        assert!(
            refused(&bson!({ "secret": "s", "payload": "%%", "payloadEncoding": "base64", "signature": "x" }))
                .contains("no Base64")
        );
        assert!(
            refused(&bson!({ "secret": "s", "payload": "x", "payloadEncoding": "hex", "signature": "x" }))
                .contains("'utf8' or 'base64'")
        );
        assert!(
            refused(&bson!({ "secret": "s", "signature": "x", "timestamp": 1, "toleranceSeconds": -1 }))
                .contains("0 or more")
        );
    }
}
