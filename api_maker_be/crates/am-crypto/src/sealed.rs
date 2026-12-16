//! Data sealed with a password a person chose : how a file of exported settings carries its secrets.
//!
//! The key is made from the password with PBKDF2-HMAC-SHA256 ([`ITERATIONS`] rounds, a salt of 16 random bytes); the
//! data is sealed with AES-256-GCM (a nonce of 12 random bytes, a tag of 16), its additional data naming what it is
//! ([`Sealed::purpose`]), so that a file sealed for one purpose is not opened as another. Nothing of the installation
//! is needed to open it : the same password opens it on any installation, and no other one does.
//!
//! What is written is [`Sealed::to_json`] : the algorithms by name, the rounds, and every byte as standard Base64.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use ring::rand::SecureRandom as _;
use ring::{aead, pbkdf2, rand};

/// Rounds of PBKDF2 a new seal uses : what OWASP asks of PBKDF2-HMAC-SHA256 (2023).
pub const ITERATIONS: u32 = 600_000;
/// The fewest and the most rounds a seal may say it used : fewer is too weak to be trusted, more would let a file
/// keep a server busy for minutes.
const ITERATIONS_RANGE: std::ops::RangeInclusive<u32> = 100_000..=10_000_000;
/// The name of the derivation, as it is written.
pub const KDF: &str = "PBKDF2-HMAC-SHA256";
/// The name of the cipher, as it is written.
pub const CIPHER: &str = "AES-256-GCM";
/// Bytes of the salt.
const SALT_LEN: usize = 16;
/// Bytes of the key.
const KEY_LEN: usize = 32;
/// The shortest password a seal is made with.
pub const MIN_PASSWORD_CHARS: usize = 8;

/// Why data could not be sealed or opened.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum SealError {
    /// The password is shorter than [`MIN_PASSWORD_CHARS`].
    #[error("the password must have at least {MIN_PASSWORD_CHARS} characters")]
    ShortPassword,
    /// The system gave no random bytes.
    #[error("no random bytes could be read")]
    Random,
    /// What should be a seal is not one : a field is missing, or is no Base64, or names another algorithm.
    #[error("this is not sealed data")]
    Malformed,
    /// The password is not the one the data was sealed with, or the data was changed.
    #[error("the password does not open this data")]
    WrongPassword,
}

/// Data sealed with a password.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sealed {
    /// What the data is for : the additional data of the seal.
    pub purpose: String,
    /// Rounds of PBKDF2.
    pub iterations: u32,
    /// The salt of PBKDF2.
    pub salt: Vec<u8>,
    /// The nonce of AES-GCM.
    pub nonce: Vec<u8>,
    /// The ciphertext, its tag at the end.
    pub data: Vec<u8>,
}

/// The key of a password, a salt and a number of rounds.
fn key_of(password: &str, salt: &[u8], iterations: u32) -> Result<aead::LessSafeKey, SealError> {
    let rounds = std::num::NonZeroU32::new(iterations).ok_or(SealError::Malformed)?;
    let mut key = [0_u8; KEY_LEN];
    pbkdf2::derive(pbkdf2::PBKDF2_HMAC_SHA256, rounds, salt, password.as_bytes(), &mut key);
    let unbound = aead::UnboundKey::new(&aead::AES_256_GCM, &key).map_err(|_| SealError::Malformed)?;
    Ok(aead::LessSafeKey::new(unbound))
}

/// `plain` sealed with `password`, for `purpose`.
///
/// # Errors
///
/// A password which is too short, or no random bytes.
pub fn seal(plain: &[u8], password: &str, purpose: &str) -> Result<Sealed, SealError> {
    if password.chars().count() < MIN_PASSWORD_CHARS {
        return Err(SealError::ShortPassword);
    }
    let random = rand::SystemRandom::new();
    let mut salt = [0_u8; SALT_LEN];
    let mut nonce = [0_u8; aead::NONCE_LEN];
    random.fill(&mut salt).map_err(|_| SealError::Random)?;
    random.fill(&mut nonce).map_err(|_| SealError::Random)?;
    let key = key_of(password, &salt, ITERATIONS)?;
    let mut data = plain.to_vec();
    key.seal_in_place_append_tag(
        aead::Nonce::assume_unique_for_key(nonce),
        aead::Aad::from(purpose.as_bytes()),
        &mut data,
    )
    .map_err(|_| SealError::Random)?;
    Ok(Sealed { purpose: purpose.to_owned(), iterations: ITERATIONS, salt: salt.to_vec(), nonce: nonce.to_vec(), data })
}

/// What `sealed` holds, opened with `password`.
///
/// # Errors
///
/// A seal which says something this module does not make, or a password which does not open it.
pub fn open(sealed: &Sealed, password: &str) -> Result<Vec<u8>, SealError> {
    if !ITERATIONS_RANGE.contains(&sealed.iterations) || sealed.salt.len() < SALT_LEN {
        return Err(SealError::Malformed);
    }
    let nonce: [u8; aead::NONCE_LEN] = sealed.nonce.as_slice().try_into().map_err(|_| SealError::Malformed)?;
    let key = key_of(password, &sealed.salt, sealed.iterations)?;
    let mut data = sealed.data.clone();
    let plain = key
        .open_in_place(aead::Nonce::assume_unique_for_key(nonce), aead::Aad::from(sealed.purpose.as_bytes()), &mut data)
        .map_err(|_| SealError::WrongPassword)?;
    Ok(plain.to_vec())
}

impl Sealed {
    /// The seal as it is written : `{ kdf, iterations, salt, cipher, nonce, data }`, the bytes in Base64. The purpose
    /// is not written : who opens the seal knows what it expects.
    #[must_use]
    pub fn to_json(&self) -> serde_json::Value {
        serde_json::json!({
            "kdf": KDF,
            "iterations": self.iterations,
            "salt": STANDARD.encode(&self.salt),
            "cipher": CIPHER,
            "nonce": STANDARD.encode(&self.nonce),
            "data": STANDARD.encode(&self.data),
        })
    }

    /// A seal as [`Self::to_json`] wrote it, to be opened for `purpose`.
    ///
    /// # Errors
    ///
    /// A field which is missing or is no Base64, or algorithms this module does not use.
    pub fn from_json(value: &serde_json::Value, purpose: &str) -> Result<Self, SealError> {
        let text = |name: &str| value.get(name).and_then(serde_json::Value::as_str).ok_or(SealError::Malformed);
        let bytes =
            |name: &str| text(name).and_then(|text| STANDARD.decode(text.trim()).map_err(|_| SealError::Malformed));
        if text("kdf")? != KDF || text("cipher")? != CIPHER {
            return Err(SealError::Malformed);
        }
        let iterations = value
            .get("iterations")
            .and_then(serde_json::Value::as_u64)
            .and_then(|rounds| u32::try_from(rounds).ok())
            .ok_or(SealError::Malformed)?;
        Ok(Self {
            purpose: purpose.to_owned(),
            iterations,
            salt: bytes("salt")?,
            nonce: bytes("nonce")?,
            data: bytes("data")?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PURPOSE: &str = "api-maker test";

    #[test]
    fn what_is_sealed_with_a_password_opens_with_it_only() {
        let sealed = seal(br#"{"passJWT":"s3cret"}"#, "correct horse", PURPOSE).expect("sealed");
        assert_eq!(sealed.iterations, ITERATIONS);
        assert_eq!((sealed.salt.len(), sealed.nonce.len()), (SALT_LEN, aead::NONCE_LEN));
        assert_eq!(open(&sealed, "correct horse").expect("opened"), br#"{"passJWT":"s3cret"}"#);
        assert_eq!(open(&sealed, "correct horsE"), Err(SealError::WrongPassword));
        // Written and read back, as a file carries it.
        let written = sealed.to_json();
        let read = Sealed::from_json(&written, PURPOSE).expect("read");
        assert_eq!(read, sealed);
        // The same data and password make another seal : a new salt, a new nonce.
        let again = seal(br#"{"passJWT":"s3cret"}"#, "correct horse", PURPOSE).expect("sealed");
        assert_ne!((&again.salt, &again.data), (&sealed.salt, &sealed.data));
    }

    #[test]
    fn a_seal_is_opened_for_its_purpose_only_and_unchanged() {
        let sealed = seal(b"data", "password-1", PURPOSE).expect("sealed");
        let other = Sealed { purpose: "something else".to_owned(), ..sealed.clone() };
        assert_eq!(open(&other, "password-1"), Err(SealError::WrongPassword));
        let mut changed = sealed;
        changed.data[0] ^= 1;
        assert_eq!(open(&changed, "password-1"), Err(SealError::WrongPassword));
    }

    #[test]
    fn what_is_no_seal_is_said_so() {
        assert_eq!(seal(b"x", "short", PURPOSE), Err(SealError::ShortPassword));
        let written = seal(b"x", "password-1", PURPOSE).expect("sealed").to_json();
        for (field, value) in [
            ("kdf", serde_json::json!("scrypt")),
            ("cipher", serde_json::json!("AES-128-CBC")),
            ("salt", serde_json::json!("not base64 !")),
            ("iterations", serde_json::json!("many")),
        ] {
            let mut changed = written.clone();
            changed[field] = value;
            assert_eq!(Sealed::from_json(&changed, PURPOSE), Err(SealError::Malformed), "{field}");
        }
        // Too few rounds, or so many that opening would keep a server busy.
        for rounds in [1_000, 50_000_000] {
            let mut changed = written.clone();
            changed["iterations"] = serde_json::json!(rounds);
            let read = Sealed::from_json(&changed, PURPOSE).expect("read");
            assert_eq!(open(&read, "password-1"), Err(SealError::Malformed), "{rounds}");
        }
    }
}
