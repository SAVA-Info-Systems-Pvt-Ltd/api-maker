//! The hashes of passwords, as Supabase Auth reads them. A new one is bcrypt. The ones a project brought along sign their people
//! in too : bcrypt of any cost, Argon2 (`$argon2id$`, `$argon2i$` : Auth0 and others), and Firebase's scrypt (`$fbscrypt$`, the
//! form Supabase's guide for a move from Firebase writes).

use aes::cipher::{BlockCipherEncrypt as _, KeyInit as _};
use base64::Engine as _;
use base64::engine::general_purpose::{STANDARD, STANDARD_NO_PAD};

use super::{AuthError, Result};

/// The most memory a hash may ask for, in KiB : 1 GiB, as GoTrue.
const MOST_MEMORY: u32 = 1024 * 1024;

/// A password hashed as GoTrue hashes it (bcrypt, cost 10, `$2a$`).
///
/// # Errors
///
/// When the hash could not be made.
pub fn hash(password: &str) -> Result<String> {
    bcrypt::hash_with_result(password, 10)
        .map(|hashed| hashed.format_for_version(bcrypt::Version::TwoA))
        .map_err(|error| AuthError::unexpected(format!("Error hashing password: {error}")))
}

/// Whether a password is the one of a hash. An empty hash is of nobody.
#[must_use]
pub fn matches(password: &str, hashed: &str) -> bool {
    if hashed.starts_with("$argon2") {
        return Argon::of(hashed).is_some_and(|argon| argon.is_of(password));
    }
    if hashed.starts_with("$fbscrypt") {
        return Firebase::of(hashed).is_some_and(|firebase| firebase.is_of(password));
    }
    !hashed.is_empty() && bcrypt::verify(password, hashed).unwrap_or(false)
}

/// Whether a text is a hash which can be read : what the server of a project may give a new user (`password_hash`).
#[must_use]
pub fn is_hash(text: &str) -> bool {
    if text.starts_with("$argon2") {
        return Argon::of(text).is_some();
    }
    if text.starts_with("$fbscrypt") {
        return Firebase::of(text).is_some();
    }
    is_bcrypt(text)
}

/// Whether a text is written as a hash of bcrypt : `$2a$10$`, then the salt and the digest. (As GoTrue, which looks no further.)
fn is_bcrypt(text: &str) -> bool {
    let Some((version, rest)) = text.strip_prefix("$2").and_then(|rest| rest.split_once('$')) else { return false };
    let cost = rest.split_once('$').map(|(cost, _)| cost).filter(|cost| cost.len() == 2);
    text.len() >= 59
        && matches!(version, "" | "a" | "b" | "x" | "y")
        && cost.and_then(|cost| cost.parse::<u8>().ok()).is_some_and(|cost| (4..=31).contains(&cost))
}

/// `name=number` of a list of settings.
fn number(setting: Option<&str>, name: &str) -> Option<u32> {
    setting?.strip_prefix(name)?.strip_prefix('=')?.parse().ok()
}

/// A hash of Argon2 in the PHC form.
struct Argon {
    algorithm: argon2::Algorithm,
    params: argon2::Params,
    salt: Vec<u8>,
    digest: Vec<u8>,
}

impl Argon {
    fn of(hashed: &str) -> Option<Self> {
        let mut parts = hashed.strip_prefix('$')?.split('$');
        let algorithm = match parts.next()? {
            "argon2id" => argon2::Algorithm::Argon2id,
            "argon2i" => argon2::Algorithm::Argon2i,
            _ => return None,
        };
        if parts.next()? != "v=19" {
            return None;
        }
        let mut cost = parts.next()?.split(',');
        let (memory, passes, lanes) = (number(cost.next(), "m")?, number(cost.next(), "t")?, number(cost.next(), "p")?);
        if cost.next().is_some() || memory > MOST_MEMORY || passes > 20 || lanes > 16 {
            return None;
        }
        let salt = STANDARD_NO_PAD.decode(parts.next()?).ok().filter(|salt| !salt.is_empty())?;
        let digest = STANDARD_NO_PAD.decode(parts.next()?).ok().filter(|digest| !digest.is_empty())?;
        let params = argon2::Params::new(memory, passes, lanes, Some(digest.len())).ok()?;
        parts.next().is_none().then_some(Self { algorithm, params, salt, digest })
    }

    fn is_of(&self, password: &str) -> bool {
        let mut made = vec![0_u8; self.digest.len()];
        argon2::Argon2::new(self.algorithm, argon2::Version::V0x13, self.params.clone())
            .hash_password_into(password.as_bytes(), &self.salt, &mut made)
            .is_ok()
            && am_crypto::hash::same_secret(&made, &self.digest)
    }
}

/// A hash of Firebase : the key of scrypt encrypts the key of the project (AES-256, CTR from zero).
struct Firebase {
    params: scrypt::Params,
    salt: Vec<u8>,
    signer_key: Vec<u8>,
    digest: Vec<u8>,
}

impl Firebase {
    fn of(hashed: &str) -> Option<Self> {
        let mut parts = hashed.strip_prefix("$fbscrypt$")?.split('$');
        let mut settings = parts.next()?.split(',');
        if settings.next()? != "v=1" {
            return None;
        }
        let (power, block, lanes) =
            (number(settings.next(), "n")?, number(settings.next(), "r")?, number(settings.next(), "p")?);
        let (mut separator, mut signer_key) = (Vec::new(), Vec::new());
        for setting in settings {
            let (name, value) = setting.split_once('=')?;
            match name {
                "ss" => separator = STANDARD.decode(value).ok()?,
                "sk" => signer_key = STANDARD.decode(value).ok()?,
                _ => return None,
            }
        }
        // 128 × r × 2^n bytes are used : no more than what a server gives for a password.
        let memory = 1_u64.checked_shl(power)?.checked_mul(u64::from(block))?.checked_mul(128)?;
        if power == 0 || lanes == 0 || lanes > 16 || memory > u64::from(MOST_MEMORY) * 1024 {
            return None;
        }
        let mut salt = STANDARD.decode(parts.next()?).ok()?;
        salt.extend(separator);
        let digest = STANDARD.decode(parts.next()?).ok()?;
        let params = scrypt::Params::new(u8::try_from(power).ok()?, block, lanes).ok()?;
        parts.next().is_none().then_some(Self { params, salt, signer_key, digest })
    }

    fn is_of(&self, password: &str) -> bool {
        let mut key = [0_u8; 32];
        if scrypt::scrypt(password.as_bytes(), &self.salt, &self.params, &mut key).is_err() {
            return false;
        }
        let cipher = aes::Aes256::new(&key.into());
        let made: Vec<u8> = self
            .signer_key
            .chunks(16)
            .enumerate()
            .flat_map(|(at, piece)| {
                let mut block = (at as u128).to_be_bytes().into();
                cipher.encrypt_block(&mut block);
                piece.iter().zip(block).map(|(letter, mask)| letter ^ mask).collect::<Vec<u8>>()
            })
            .collect();
        !made.is_empty() && am_crypto::hash::same_secret(&made, &self.digest)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_hash_is_bcrypt() {
        let made = hash("Sample-Passw0rd!").unwrap();
        assert!(made.starts_with("$2a$10$"), "{made}");
        assert!(is_hash(&made) && matches("Sample-Passw0rd!", &made));
        assert!(!matches("Sample-Passw0rd", &made) && !matches("", ""));
    }

    /// The hashes of GoTrue's own tests (`internal/crypto/password_test.go`).
    #[test]
    fn the_hashes_of_other_services_are_read() {
        for (hashed, password) in include_str!("../testdata/gotrue/hashes.txt")
            .lines()
            .filter(|line| !line.is_empty() && !line.starts_with('#'))
            .filter_map(|line| line.split_once('\t'))
        {
            assert!(is_hash(hashed), "{hashed}");
            assert!(matches(password, hashed), "{hashed}");
            assert!(!matches(&format!("{password}!"), hashed), "{hashed}");
        }
    }

    #[test]
    fn what_is_no_hash_is_none() {
        for text in [
            "",
            "plain",
            "$argon2d$v=19$m=16,t=3,p=1$aaaaaaaa$bbbbbbbb",
            "$argon2id$v=16$m=16,t=3,p=1$aaaaaaaa$bbbbbbbb",
            "$argon2id$v=19$m=4194304,t=3,p=1$aaaaaaaa$bbbbbbbb",
            "$fbscrypt$v=2,n=14,r=8,p=1$aaaa$bbbb",
            "$fbscrypt$v=1,n=40,r=8,p=1$aaaa$bbbb",
            "$2b$10$short",
        ] {
            assert!(!is_hash(text), "{text}");
            assert!(!matches("x", text), "{text}");
        }
    }
}
