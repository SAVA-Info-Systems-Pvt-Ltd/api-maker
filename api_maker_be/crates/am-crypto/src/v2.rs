//! The second format of the values API Maker encrypts with a secret of its settings : `v2:` and what is sealed.
//!
//! The formats of the Node.js backend ([`crate::fixed_iv`], [`crate::passphrase`]) hide a value and prove nothing
//! about it : a ciphertext which was changed decrypts to something else, or fails in a way which tells who changed it
//! a little about the plain text each time (AES-CBC without a MAC). This one seals : AES-256-GCM, so a value opens
//! as what was sealed or not at all.
//!
//! ```text
//! v2:<Base64 for URLs, no padding, of : nonce (12 bytes), ciphertext, tag (16 bytes)>
//! ```
//!
//! - **The key** is not the secret of the settings itself : HKDF-SHA256 of it, with the salt [`SALT`] and an info
//!   which names the purpose (`am-v2 <purpose> key`). A value sealed for one purpose does not open as another, and
//!   the purpose is the additional data of the seal as well.
//! - **The nonce** of [`seal`] is 12 random bytes : the same value sealed twice gives two texts.
//! - [`seal_same`] gives the same text for the same value, for what has to stay the same when it is saved again
//!   unchanged (a password a token is compared with, [`crate::fixed_iv`] before it). Its nonce is made from the
//!   value : the first 12 bytes of HMAC-SHA256 of it, under a key of its own (the info `am-v2 <purpose> nonce`). Two
//!   values get the same nonce when those 96 bits meet, which no installation comes near; who reads the database
//!   learns which rows hold the same value, as before, and nothing more.
//!
//! Both are opened by [`open`]. What is written by the formats of the Node.js backend never begins with `v2:`
//! (hexadecimal letters with a substitution, or Base64 which begins with `U2FsdGVk`), so a reader tells them apart
//! by the beginning ([`is`]) : [`crate::fixed_iv::decrypt`] and [`crate::passphrase::decrypt`] read both.

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use hmac::{Hmac, KeyInit as _, Mac as _};
use ring::rand::SecureRandom as _;
use ring::{aead, hkdf, rand};
use sha2::Sha256;

/// What every value of this format begins with.
pub const PREFIX: &str = "v2:";
/// The salt of HKDF.
pub const SALT: &[u8] = b"am-v2 salt";
/// The purpose of the values API Maker keeps in its own database, sealed with `passDBEncryptDecrypt`.
pub const STORED: &str = "stored";
/// The purpose of the values sealed with a passphrase, where [`crate::passphrase`] was before.
pub const PASSPHRASE: &str = "passphrase";
/// Bytes of a key of AES-256.
const KEY_LEN: usize = 32;
/// Bytes of the tag at the end of what is sealed.
const TAG_LEN: usize = 16;

/// Why a value could not be sealed or opened.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    /// The system gave no random bytes.
    #[error("no random bytes could be read")]
    Random,
    /// The text is no value of this format : it does not begin with `v2:`, is no Base64, or is too short.
    #[error("not a value of the v2 format")]
    Malformed,
    /// The value was not sealed with this secret for this purpose, or was changed since.
    #[error("the value does not open : it was sealed with another secret or for another purpose, or was changed")]
    Unreadable,
    /// What was sealed is no text.
    #[error("the value is no text")]
    NotText,
}

/// Whether a text is a value of this format, by its beginning.
#[must_use]
pub fn is(text: &str) -> bool {
    text.starts_with(PREFIX)
}

/// 32 bytes of HKDF-SHA256 of `secret`, for `purpose` and `what` of it (`key`, `nonce`).
fn derived(secret: &[u8], purpose: &str, what: &str) -> Result<[u8; KEY_LEN], Error> {
    let info = format!("am-v2 {purpose} {what}");
    let mut out = [0_u8; KEY_LEN];
    hkdf::Salt::new(hkdf::HKDF_SHA256, SALT)
        .extract(secret)
        .expand(&[info.as_bytes()], hkdf::HKDF_SHA256)
        .and_then(|okm| okm.fill(&mut out))
        .map_err(|_| Error::Malformed)?;
    Ok(out)
}

fn key_of(secret: &[u8], purpose: &str) -> Result<aead::LessSafeKey, Error> {
    let unbound =
        aead::UnboundKey::new(&aead::AES_256_GCM, &derived(secret, purpose, "key")?).map_err(|_| Error::Malformed)?;
    Ok(aead::LessSafeKey::new(unbound))
}

fn sealed_with(nonce: [u8; aead::NONCE_LEN], plain: &str, secret: &str, purpose: &str) -> Result<String, Error> {
    let key = key_of(secret.as_bytes(), purpose)?;
    let mut sealed = Vec::with_capacity(aead::NONCE_LEN + plain.len() + TAG_LEN);
    sealed.extend_from_slice(&nonce);
    sealed.extend_from_slice(plain.as_bytes());
    let tag = key
        .seal_in_place_separate_tag(
            aead::Nonce::assume_unique_for_key(nonce),
            aead::Aad::from(purpose.as_bytes()),
            &mut sealed[aead::NONCE_LEN..],
        )
        .map_err(|_| Error::Unreadable)?;
    sealed.extend_from_slice(tag.as_ref());
    Ok(format!("{PREFIX}{}", URL_SAFE_NO_PAD.encode(sealed)))
}

/// `plain` sealed with `secret` for `purpose`, with a nonce of random bytes : another text every time.
///
/// # Errors
///
/// When no random bytes can be read.
pub fn seal(plain: &str, secret: &str, purpose: &str) -> Result<String, Error> {
    let mut nonce = [0_u8; aead::NONCE_LEN];
    rand::SystemRandom::new().fill(&mut nonce).map_err(|_| Error::Random)?;
    sealed_with(nonce, plain, secret, purpose)
}

/// `plain` sealed with `secret` for `purpose`, the same text every time : its nonce is made from the value, under a
/// key of its own.
///
/// # Errors
///
/// Never in practice : the errors of the library.
pub fn seal_same(plain: &str, secret: &str, purpose: &str) -> Result<String, Error> {
    let mut mac =
        Hmac::<Sha256>::new_from_slice(&derived(secret.as_bytes(), purpose, "nonce")?).map_err(|_| Error::Malformed)?;
    mac.update(plain.as_bytes());
    let mut nonce = [0_u8; aead::NONCE_LEN];
    nonce.copy_from_slice(&mac.finalize().into_bytes()[..aead::NONCE_LEN]);
    sealed_with(nonce, plain, secret, purpose)
}

/// What a value of this format holds, opened with `secret` for `purpose`.
///
/// # Errors
///
/// [`Error::Malformed`] for a text which is no value of this format, [`Error::Unreadable`] for one which was not
/// sealed with this secret for this purpose or was changed, [`Error::NotText`] for one which holds no text.
pub fn open(sealed: &str, secret: &str, purpose: &str) -> Result<String, Error> {
    let encoded = sealed.strip_prefix(PREFIX).ok_or(Error::Malformed)?;
    let mut bytes = URL_SAFE_NO_PAD.decode(encoded).map_err(|_| Error::Malformed)?;
    if bytes.len() < aead::NONCE_LEN + TAG_LEN {
        return Err(Error::Malformed);
    }
    let mut nonce = [0_u8; aead::NONCE_LEN];
    nonce.copy_from_slice(&bytes[..aead::NONCE_LEN]);
    let key = key_of(secret.as_bytes(), purpose)?;
    let length = key
        .open_within(
            aead::Nonce::assume_unique_for_key(nonce),
            aead::Aad::from(purpose.as_bytes()),
            &mut bytes,
            aead::NONCE_LEN..,
        )
        .map_err(|_| Error::Unreadable)?
        .len();
    bytes.truncate(length);
    String::from_utf8(bytes).map_err(|_| Error::NotText)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECRET: &str = "0123456789abcdef0123456789abcdef";

    #[test]
    fn a_value_opens_as_what_was_sealed() {
        for plain in ["", "a", "hello world", "é中😀\u{0}\n", &"long ".repeat(10_000)] {
            for sealed in [seal(plain, SECRET, STORED), seal_same(plain, SECRET, STORED)] {
                let sealed = sealed.expect("sealed");
                assert!(is(&sealed), "{sealed}");
                assert_eq!(open(&sealed, SECRET, STORED).as_deref(), Ok(plain));
                // Letters of Base64 for URLs only, after the beginning : it goes into any text as it is.
                assert!(
                    sealed[PREFIX.len()..].bytes().all(|byte| byte.is_ascii_alphanumeric() || b"-_".contains(&byte))
                );
                // 12 bytes of nonce and 16 of tag around the text.
                let bytes = URL_SAFE_NO_PAD.decode(&sealed[PREFIX.len()..]).expect("Base64");
                assert_eq!(bytes.len(), 12 + plain.len() + 16);
            }
        }
    }

    #[test]
    fn a_seal_is_another_text_every_time_and_the_same_one_where_it_has_to_stay() {
        let (first, second) = (seal("a password", SECRET, STORED), seal("a password", SECRET, STORED));
        assert_ne!(first, second);
        let (first, second) = (seal_same("a password", SECRET, STORED), seal_same("a password", SECRET, STORED));
        assert_eq!(first, second);
        // Another value, another secret, another purpose : another text, and another nonce.
        let same = first.expect("sealed");
        for other in [
            seal_same("a passwore", SECRET, STORED),
            seal_same("a password", "another secret of thirty two byte", STORED),
            seal_same("a password", SECRET, PASSPHRASE),
        ] {
            let other = other.expect("sealed");
            assert_ne!(other, same);
            assert_ne!(other[..PREFIX.len() + 16], same[..PREFIX.len() + 16], "the nonce");
        }
        // Nothing of the value shows : a value and one which begins the same have nothing in common.
        let longer = seal_same("a password and more", SECRET, STORED).expect("sealed");
        assert_ne!(longer[..PREFIX.len() + 24], same[..PREFIX.len() + 24]);
    }

    #[test]
    fn a_value_which_was_changed_does_not_open() {
        let sealed = seal_same("the connection string of a database", SECRET, STORED).expect("sealed");
        let bytes = URL_SAFE_NO_PAD.decode(&sealed[PREFIX.len()..]).expect("Base64");
        // Any bit of it : of the nonce, of the ciphertext, of the tag.
        for at in 0..bytes.len() {
            for bit in [0x01_u8, 0x80] {
                let mut changed = bytes.clone();
                changed[at] ^= bit;
                let changed = format!("{PREFIX}{}", URL_SAFE_NO_PAD.encode(changed));
                assert_eq!(open(&changed, SECRET, STORED), Err(Error::Unreadable), "byte {at}");
            }
        }
        // Cut short, made longer, or put together from two values.
        let other = seal_same("another value", SECRET, STORED).expect("sealed");
        let other = URL_SAFE_NO_PAD.decode(&other[PREFIX.len()..]).expect("Base64");
        for changed in [
            bytes[..bytes.len() - 1].to_vec(),
            [bytes.clone(), vec![0]].concat(),
            [&bytes[..12], &other[12..]].concat(),
            [&other[..12], &bytes[12..]].concat(),
        ] {
            let changed = format!("{PREFIX}{}", URL_SAFE_NO_PAD.encode(changed));
            assert_eq!(open(&changed, SECRET, STORED), Err(Error::Unreadable));
        }
        // Another secret, another purpose.
        assert_eq!(open(&sealed, "another secret of thirty two byte", STORED), Err(Error::Unreadable));
        assert_eq!(open(&sealed, SECRET, PASSPHRASE), Err(Error::Unreadable));
        assert_eq!(open(&sealed, "", STORED), Err(Error::Unreadable));
    }

    #[test]
    fn what_is_no_value_of_the_format_is_told_apart() {
        // What the formats of the Node.js backend write never begins the same.
        let node = crate::fixed_iv::encrypt("hello world", SECRET).expect("encrypted");
        let crypto_js =
            crate::passphrase::encrypt(crate::passphrase::Cipher::Aes, "hello world", SECRET).expect("encrypted");
        for other in [node.as_str(), crypto_js.as_str(), "", "v2", "V2:abc", " v2:abc", "plain text"] {
            assert!(!is(other), "{other}");
            assert_eq!(open(other, SECRET, STORED), Err(Error::Malformed), "{other}");
        }
        // Nothing, no Base64, Base64 of another alphabet or with padding, and fewer bytes than a nonce and a tag.
        let short = format!("v2:{}", URL_SAFE_NO_PAD.encode([0_u8; 27]));
        for malformed in ["v2:", "v2:abc", "v2:not base64 !", "v2:A", "v2:AAAA=", "v2:AA+/", short.as_str()] {
            assert!(is(malformed));
            assert_eq!(open(malformed, SECRET, STORED), Err(Error::Malformed), "{malformed}");
        }
        // As long as a seal of nothing, and no seal.
        assert_eq!(open(&format!("v2:{}", URL_SAFE_NO_PAD.encode([0_u8; 28])), SECRET, STORED), Err(Error::Unreadable));
        // Bytes which are no text, sealed by something else with the same key.
        let key = key_of(SECRET.as_bytes(), STORED).expect("a key");
        let mut sealed = vec![7_u8; 12];
        sealed.extend_from_slice(&[0xff, 0xfe]);
        let tag = key
            .seal_in_place_separate_tag(
                aead::Nonce::assume_unique_for_key([7; 12]),
                aead::Aad::from(STORED.as_bytes()),
                &mut sealed[12..],
            )
            .expect("sealed");
        sealed.extend_from_slice(tag.as_ref());
        assert_eq!(open(&format!("v2:{}", URL_SAFE_NO_PAD.encode(sealed)), SECRET, STORED), Err(Error::NotText));
    }

    /// What Node.js 22 writes with the same recipe (`crypto.hkdfSync`, `createHmac`, `createCipheriv('aes-256-gcm')`
    /// with the purpose as its additional data) : another program reads and writes the format from its description
    /// alone.
    #[test]
    fn the_format_is_the_one_its_description_says() {
        assert_eq!(hex::encode(derived(SECRET.as_bytes(), STORED, "key").expect("derived")), VECTOR_KEY);
        assert_eq!(hex::encode(derived(SECRET.as_bytes(), STORED, "nonce").expect("derived")), VECTOR_NONCE_KEY);
        assert_eq!(seal_same("hello world", SECRET, STORED).as_deref(), Ok(VECTOR_SEALED));
        assert_eq!(open(VECTOR_SEALED, SECRET, STORED).as_deref(), Ok("hello world"));
    }

    const VECTOR_KEY: &str = "4a7eb25812fa9f8788d447a97edf45732df79c6d9c6b2238ba06207afe641c51";
    const VECTOR_NONCE_KEY: &str = "839db7fb217aa986bc8c77e840e9a59c5574ac972139389ac19557a1558267a3";
    const VECTOR_SEALED: &str = "v2:dcPtqs3eEsBWdvgOE1yWCf5Hnz3ieT9wKnfOo5zNCq-Gj784qDEp";
}
