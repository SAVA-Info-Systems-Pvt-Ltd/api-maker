//! Codes of authenticator apps (`TotpUtils`) : base32 secrets (RFC 4648), HOTP (RFC 4226) and TOTP (RFC 6238)
//! with what every authenticator app takes for granted : HMAC-SHA1, 6 digits, a step of 30 seconds.

use hmac::{Hmac, KeyInit, Mac};
use sha1::Sha1;

/// Seconds a code lives.
const STEP_SECONDS: i64 = 30;
/// Digits of a code.
pub(crate) const DIGITS: usize = 6;
/// Steps before and after now whose codes are taken : a phone whose clock is a little off still works.
const ALLOWED_DRIFT_STEPS: i64 = 1;

const ALPHABET: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";

/// A new secret : 20 random bytes, written as 32 base32 characters without padding.
pub(crate) fn new_secret() -> String {
    let mut bytes = [0_u8; 20];
    if getrandom::fill(&mut bytes).is_err() {
        bytes[..16].copy_from_slice(&uuid::Uuid::new_v4().into_bytes());
        bytes[16..].copy_from_slice(&uuid::Uuid::new_v4().into_bytes()[..4]);
    }
    base32_encode(&bytes)
}

/// Bytes in base32, without padding.
pub(crate) fn base32_encode(bytes: &[u8]) -> String {
    let mut bits = 0_u32;
    let mut value = 0_u32;
    let mut out = String::with_capacity(bytes.len() * 8 / 5 + 1);
    for byte in bytes {
        value = (value << 8) | u32::from(*byte);
        bits += 8;
        while bits >= 5 {
            out.push(char::from(ALPHABET[((value >> (bits - 5)) & 31) as usize]));
            bits -= 5;
        }
        value &= (1 << bits) - 1;
    }
    if bits > 0 {
        out.push(char::from(ALPHABET[((value << (5 - bits)) & 31) as usize]));
    }
    out
}

/// The bytes of a base32 text. Spaces, dashes, `=` and lower case are taken, as people type secrets by hand.
pub(crate) fn base32_decode(input: &str) -> Option<Vec<u8>> {
    let mut bits = 0_u32;
    let mut value = 0_u32;
    let mut out = Vec::new();
    for character in
        input.chars().filter(|character| !character.is_whitespace() && *character != '=' && *character != '-')
    {
        let upper = character.to_ascii_uppercase();
        let index = ALPHABET.iter().position(|letter| char::from(*letter) == upper)?;
        value = (value << 5) | u32::try_from(index).ok()?;
        bits += 5;
        if bits >= 8 {
            out.push(u8::try_from((value >> (bits - 8)) & 255).ok()?);
            bits -= 8;
        }
        value &= (1 << bits) - 1;
    }
    Some(out)
}

/// The code of a counter.
fn hotp(key: &[u8], counter: u64) -> Option<String> {
    let mut mac = Hmac::<Sha1>::new_from_slice(key).ok()?;
    mac.update(&counter.to_be_bytes());
    let hash = mac.finalize().into_bytes();
    let offset = usize::from(hash[hash.len() - 1] & 0x0f);
    let binary = (u32::from(hash[offset] & 0x7f) << 24)
        | (u32::from(hash[offset + 1]) << 16)
        | (u32::from(hash[offset + 2]) << 8)
        | u32::from(hash[offset + 3]);
    Some(format!("{:0width$}", binary % 1_000_000, width = DIGITS))
}

/// The code of a moment, in milliseconds since 1970.
#[cfg(test)]
pub(crate) fn code_at(secret: &str, millis: i64) -> Option<String> {
    let counter = u64::try_from(millis.div_euclid(1000).div_euclid(STEP_SECONDS)).ok()?;
    hotp(&base32_decode(secret)?, counter)
}

/// Whether a code is the code of now, or of the steps around it. Every step is compared the same way whichever
/// one matches, and without stopping early, so the time of an answer tells nothing.
pub(crate) fn verify(secret: &str, code: &str, now_millis: i64) -> bool {
    let cleaned: String = code.chars().filter(|character| !character.is_whitespace()).collect();
    if secret.is_empty() || cleaned.len() != DIGITS || !cleaned.bytes().all(|byte| byte.is_ascii_digit()) {
        return false;
    }
    let Some(key) = base32_decode(secret) else { return false };
    let current = now_millis.div_euclid(1000).div_euclid(STEP_SECONDS);
    let mut matched = false;
    for drift in -ALLOWED_DRIFT_STEPS..=ALLOWED_DRIFT_STEPS {
        let Ok(counter) = u64::try_from(current + drift) else { continue };
        let Some(candidate) = hotp(&key, counter) else { return false };
        if constant_time_equals(&candidate, &cleaned) {
            matched = true;
        }
    }
    matched
}

/// Whether two texts are the same, in a time which depends on their length only.
pub(crate) fn constant_time_equals(first: &str, second: &str) -> bool {
    use subtle::ConstantTimeEq;
    first.len() == second.len() && bool::from(first.as_bytes().ct_eq(second.as_bytes()))
}

/// The address an authenticator app reads from the QR code :
/// `otpauth://totp/<issuer>:<account>?secret=…&issuer=…&algorithm=SHA1&digits=6&period=30`.
pub(crate) fn otp_auth_uri(issuer: &str, account: &str, secret: &str) -> String {
    let issuer = crate::engine::mongo::encode_uri_component(if issuer.is_empty() { "Admin Panel" } else { issuer });
    let account = crate::engine::mongo::encode_uri_component(if account.is_empty() { "user" } else { account });
    format!(
        "otpauth://totp/{issuer}:{account}?secret={secret}&issuer={issuer}&algorithm=SHA1&digits={DIGITS}&period={STEP_SECONDS}"
    )
}

/// The secret in groups of four, for the person who types it in.
pub(crate) fn for_display(secret: &str) -> String {
    let characters: Vec<char> = secret.chars().collect();
    characters.chunks(4).map(|group| group.iter().collect::<String>()).collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// RFC 6238, appendix B, for SHA1 : the secret `12345678901234567890`.
    #[test]
    fn the_codes_of_the_rfc() {
        let secret = base32_encode(b"12345678901234567890");
        assert_eq!(secret, "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ");
        for (seconds, code) in [
            (59, "287082"),
            (1_111_111_109, "081804"),
            (1_111_111_111, "050471"),
            (1_234_567_890, "005924"),
            (2_000_000_000, "279037"),
        ] {
            assert_eq!(code_at(&secret, seconds * 1000).as_deref(), Some(code), "{seconds}");
        }
        assert!(verify(&secret, "287082", 59_000));
        assert!(verify(&secret, "287 082", 89_000), "the step before is taken");
        assert!(!verify(&secret, "287082", 119_000), "two steps before is not");
        assert!(!verify(&secret, "28708", 59_000));
        assert!(!verify("", "287082", 59_000));
        assert!(!verify("not base32 !", "287082", 59_000));
    }

    #[test]
    fn base32_is_read_as_people_type_it() {
        assert_eq!(base32_decode("gezd-gnbv gy3t qojq===").as_deref(), Some(&b"1234567890"[..]));
        assert_eq!(base32_encode(b"f"), "MY");
        assert_eq!(base32_decode("MY").as_deref(), Some(&b"f"[..]));
        assert_eq!(new_secret().len(), 32);
        assert_eq!(for_display("ABCDEFGHIJ"), "ABCD EFGH IJ");
    }

    #[test]
    fn the_address_names_the_issuer_twice() {
        assert_eq!(
            otp_auth_uri("API Maker", "a@b.c", "SECRET"),
            "otpauth://totp/API%20Maker:a%40b.c?secret=SECRET&issuer=API%20Maker&algorithm=SHA1&digits=6&period=30"
        );
    }
}
