//! Encryption with a passphrase, in the format of `CryptoJS.<cipher>.encrypt(text, passphrase).toString()`.
//!
//! The output is Base64 of `"Salted__" + 8 salt bytes + ciphertext`. Key and IV come from the passphrase and the
//! salt through OpenSSL's `EVP_BytesToKey` with MD5 and one iteration. Schema fields marked for encryption, the
//! encrypt / decrypt system APIs and the payloads exchanged with frontends all use this format.
//!
//! Decryption reproduces CryptoJS for wrong input as well, because callers and tests observe it : nothing is
//! validated, a wrong passphrase mostly gives empty text, sometimes an error for bytes which are not UTF-8.

use aes::Aes256;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use cbc::cipher::block_padding::{NoPadding, Pkcs7};
use cbc::cipher::{BlockModeDecrypt as _, BlockModeEncrypt as _, KeyInit as _, KeyIvInit as _, StreamCipher as _};
use des::TdesEde3;
use md5::{Digest as _, Md5};
use rc4::Rc4;

const SALT_PREFIX: &[u8; 8] = b"Salted__";
const SALT_LEN: usize = 8;

/// The ciphers CryptoJS offers under these names, with its key sizes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cipher {
    /// AES-256 in CBC mode with PKCS#7 padding.
    Aes,
    /// RC4 with a 256 bit key.
    Rc4,
    /// Triple DES (three keys) in CBC mode with PKCS#7 padding.
    TripleDes,
}

impl Cipher {
    const fn key_len(self) -> usize {
        match self {
            Self::Aes | Self::Rc4 => 32,
            Self::TripleDes => 24,
        }
    }

    const fn iv_len(self) -> usize {
        match self {
            Self::Aes => 16,
            Self::Rc4 => 0,
            Self::TripleDes => 8,
        }
    }

    /// Bytes per block. `1` for the stream cipher.
    const fn block_len(self) -> usize {
        match self {
            Self::Aes => 16,
            Self::Rc4 => 1,
            Self::TripleDes => 8,
        }
    }
}

/// Why text could not be encrypted or decrypted.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    /// The decrypted bytes are not UTF-8 : the passphrase or the cipher is not the one the text was encrypted with.
    #[error("Malformed UTF-8 data")]
    MalformedUtf8,
    /// The operating system gave no random bytes for the salt.
    #[error("no random bytes available: {0}")]
    Random(String),
}

/// Encrypts `text` with a random salt.
///
/// # Errors
///
/// Only when the operating system has no random bytes to give.
pub fn encrypt(cipher: Cipher, text: &str, passphrase: &str) -> Result<String, Error> {
    Ok(encrypt_with_salt(cipher, text, passphrase, random_salt()?))
}

/// Encrypts `text` with the given salt. The same input always gives the same output.
#[must_use]
pub fn encrypt_with_salt(cipher: Cipher, text: &str, passphrase: &str, salt: [u8; SALT_LEN]) -> String {
    let (key, iv) = derive_key_and_iv(cipher, passphrase.as_bytes(), salt);
    let ciphertext = match cipher {
        Cipher::Aes => cbc::Encryptor::<Aes256>::new_from_slices(&key, &iv)
            .map(|encryptor| encryptor.encrypt_padded_vec::<Pkcs7>(text.as_bytes())),
        Cipher::TripleDes => cbc::Encryptor::<TdesEde3>::new_from_slices(&key, &iv)
            .map(|encryptor| encryptor.encrypt_padded_vec::<Pkcs7>(text.as_bytes())),
        Cipher::Rc4 => Rc4::new_from_slice(&key).map(|mut rc4| {
            let mut data = text.as_bytes().to_vec();
            rc4.apply_keystream(&mut data);
            data
        }),
    }
    .unwrap_or_default(); // the derived key and IV always have the lengths of the cipher.

    let mut output = Vec::with_capacity(SALT_PREFIX.len() + SALT_LEN + ciphertext.len());
    output.extend_from_slice(SALT_PREFIX);
    output.extend_from_slice(&salt);
    output.extend_from_slice(&ciphertext);
    STANDARD.encode(output)
}

/// Decrypts text made by [`encrypt`] or by CryptoJS.
///
/// A value of the second format ([`crate::v2`], sealed with the same passphrase for [`crate::v2::PASSPHRASE`]) is
/// opened as what it is, whatever `cipher` : it says itself how it was sealed. No text of [`encrypt`] begins as such
/// a value does : Base64 has no `:`.
///
/// # Errors
///
/// [`Error::MalformedUtf8`] when the decrypted bytes are not text, and for a sealed value which does not open. Wrong
/// input of the first format does not always fail : like CryptoJS, it mostly decrypts to empty text.
pub fn decrypt(cipher: Cipher, encrypted: &str, passphrase: &str) -> Result<String, Error> {
    if crate::v2::is(encrypted) {
        return crate::v2::open(encrypted, passphrase, crate::v2::PASSPHRASE).map_err(|_| Error::MalformedUtf8);
    }
    let mut data = cryptojs_base64_decode(encrypted);

    // Without the "Salted__" header CryptoJS derives the key from a salt it makes up : the result is noise.
    let salt = if data.len() >= SALT_PREFIX.len() && data[..SALT_PREFIX.len()] == SALT_PREFIX[..] {
        let mut salt = [0_u8; SALT_LEN];
        let available = data.len().min(SALT_PREFIX.len() + SALT_LEN) - SALT_PREFIX.len();
        salt[..available].copy_from_slice(&data[SALT_PREFIX.len()..SALT_PREFIX.len() + available]);
        data.drain(..data.len().min(SALT_PREFIX.len() + SALT_LEN));
        salt
    } else {
        random_salt()?
    };

    let (key, iv) = derive_key_and_iv(cipher, passphrase.as_bytes(), salt);
    let length = data.len();
    let block_len = cipher.block_len();
    data.resize(length.div_ceil(block_len) * block_len, 0); // a cut last block is processed as if zero filled.

    let decrypted = match cipher {
        Cipher::Aes => cbc::Decryptor::<Aes256>::new_from_slices(&key, &iv)
            .ok()
            .and_then(|decryptor| decryptor.decrypt_padded_vec::<NoPadding>(&data).ok()),
        Cipher::TripleDes => cbc::Decryptor::<TdesEde3>::new_from_slices(&key, &iv)
            .ok()
            .and_then(|decryptor| decryptor.decrypt_padded_vec::<NoPadding>(&data).ok()),
        Cipher::Rc4 => Rc4::new_from_slice(&key).ok().map(|mut rc4| {
            rc4.apply_keystream(&mut data);
            data
        }),
    };
    let mut decrypted = decrypted.unwrap_or_default();
    decrypted.truncate(length);

    // The padding is not checked : the last byte says how many bytes to drop, whatever it is.
    if cipher != Cipher::Rc4 {
        let padding = decrypted.last().map_or(0, |last| usize::from(*last));
        decrypted.truncate(decrypted.len().saturating_sub(padding));
    }
    String::from_utf8(decrypted).map_err(|_| Error::MalformedUtf8)
}

fn random_salt() -> Result<[u8; SALT_LEN], Error> {
    let mut salt = [0_u8; SALT_LEN];
    getrandom::fill(&mut salt).map_err(|error| Error::Random(error.to_string()))?;
    Ok(salt)
}

/// OpenSSL's `EVP_BytesToKey` with MD5 and one iteration : `D1 = MD5(pass + salt)`, `Dn = MD5(Dn-1 + pass + salt)`.
fn derive_key_and_iv(cipher: Cipher, passphrase: &[u8], salt: [u8; SALT_LEN]) -> (Vec<u8>, Vec<u8>) {
    let wanted = cipher.key_len() + cipher.iv_len();
    let mut derived = Vec::with_capacity(wanted + 16);
    let mut block: Vec<u8> = Vec::new();
    while derived.len() < wanted {
        let mut hasher = Md5::new();
        hasher.update(&block);
        hasher.update(passphrase);
        hasher.update(salt);
        block = hasher.finalize().to_vec();
        derived.extend_from_slice(&block);
    }
    derived.truncate(wanted);
    let iv = derived.split_off(cipher.key_len());
    (derived, iv)
}

/// Base64 the way CryptoJS parses it : the text ends at the first `=`, characters outside the alphabet count as
/// zero bits, and a last group of `n` characters gives `n - 1` bytes.
fn cryptojs_base64_decode(text: &str) -> Vec<u8> {
    let sextets: Vec<u8> = text
        .encode_utf16()
        .take_while(|unit| *unit != u16::from(b'='))
        .map(|unit| u8::try_from(unit).ok().and_then(base64_value).unwrap_or(0))
        .collect();

    let mut bytes = Vec::with_capacity(sextets.len() / 4 * 3 + 3);
    for group in sextets.chunks(4) {
        let value = |index: usize| u32::from(group.get(index).copied().unwrap_or(0));
        let bits = value(0) << 18 | value(1) << 12 | value(2) << 6 | value(3);
        let [_, first, second, third] = bits.to_be_bytes();
        bytes.extend_from_slice(&[first, second, third][..group.len() - 1]);
    }
    bytes
}

fn base64_value(character: u8) -> Option<u8> {
    match character {
        b'A'..=b'Z' => Some(character - b'A'),
        b'a'..=b'z' => Some(character - b'a' + 26),
        b'0'..=b'9' => Some(character - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SALT: [u8; 8] = [1, 2, 3, 4, 5, 6, 7, 8];

    /// Outputs of `CryptoJS.<cipher>.encrypt(text, passphrase, { salt }).toString()`.
    #[test]
    fn encrypts_like_cryptojs() {
        assert_eq!(
            encrypt_with_salt(Cipher::Aes, "hello world", "password", SALT),
            "U2FsdGVkX18BAgMEBQYHCB/jznCffog+0Y5ov+s0rzY="
        );
        assert_eq!(
            encrypt_with_salt(Cipher::Aes, "", "password", SALT),
            "U2FsdGVkX18BAgMEBQYHCAyeQklqYKrK9lsz9jrqss0="
        );
        assert_eq!(
            encrypt_with_salt(Cipher::Aes, "ગુજરાતી text ✓ 1234567890123456", "p@ss ✓", SALT),
            "U2FsdGVkX18BAgMEBQYHCNoWddzXWSaqsSpbjKWgmdKqeOl6Ukx+3HVYJXvoTCLjc/Bl22TDSPChFgpCHJWWoA=="
        );
        assert_eq!(
            encrypt_with_salt(Cipher::Rc4, "hello world", "password", SALT),
            "U2FsdGVkX18BAgMEBQYHCA6x1sAhTHav6Kwl"
        );
        assert_eq!(
            encrypt_with_salt(Cipher::TripleDes, "hello world", "password", SALT),
            "U2FsdGVkX18BAgMEBQYHCCuQPN+Pl2ivDW6ZCeOcvV0="
        );
    }

    #[test]
    fn decrypts_what_cryptojs_encrypted() {
        assert_eq!(
            decrypt(Cipher::Aes, "U2FsdGVkX18BAgMEBQYHCB/jznCffog+0Y5ov+s0rzY=", "password").as_deref(),
            Ok("hello world")
        );
        assert_eq!(decrypt(Cipher::Aes, "U2FsdGVkX18BAgMEBQYHCAyeQklqYKrK9lsz9jrqss0=", "password").as_deref(), Ok(""));
        assert_eq!(
            decrypt(
                Cipher::Aes,
                "U2FsdGVkX18BAgMEBQYHCNoWddzXWSaqsSpbjKWgmdKqeOl6Ukx+3HVYJXvoTCLjc/Bl22TDSPChFgpCHJWWoA==",
                "p@ss ✓"
            )
            .as_deref(),
            Ok("ગુજરાતી text ✓ 1234567890123456")
        );
        assert_eq!(
            decrypt(Cipher::Rc4, "U2FsdGVkX18BAgMEBQYHCA6x1sAhTHav6Kwl", "password").as_deref(),
            Ok("hello world")
        );
        assert_eq!(
            decrypt(Cipher::TripleDes, "U2FsdGVkX18BAgMEBQYHCCuQPN+Pl2ivDW6ZCeOcvV0=", "password").as_deref(),
            Ok("hello world")
        );
    }

    #[test]
    fn a_value_of_the_second_format_is_opened_as_what_it_is() {
        let sealed = crate::v2::seal("hello world", "password", crate::v2::PASSPHRASE).expect("sealed");
        // It says itself how it was sealed : whatever cipher its reader would have used.
        for cipher in [Cipher::Aes, Cipher::Rc4, Cipher::TripleDes] {
            assert_eq!(decrypt(cipher, &sealed, "password").as_deref(), Ok("hello world"));
            assert_eq!(decrypt(cipher, &sealed, "another password"), Err(Error::MalformedUtf8));
        }
        // One sealed for something else is not read here.
        let other = crate::v2::seal("hello world", "password", crate::v2::STORED).expect("sealed");
        assert_eq!(decrypt(Cipher::Aes, &other, "password"), Err(Error::MalformedUtf8));
        // What this module writes always begins with the salt header of OpenSSL, in Base64 : never as a sealed value.
        for cipher in [Cipher::Aes, Cipher::Rc4, Cipher::TripleDes] {
            let written = encrypt(cipher, "v2:hello", "v2:password").expect("random bytes");
            assert!(written.starts_with("U2FsdGVkX1") && !crate::v2::is(&written), "{written}");
        }
    }

    #[test]
    fn a_random_salt_gives_a_different_text_which_decrypts_to_the_same() {
        for cipher in [Cipher::Aes, Cipher::Rc4, Cipher::TripleDes] {
            let first = encrypt(cipher, "secret value", "passphrase").expect("random bytes");
            let second = encrypt(cipher, "secret value", "passphrase").expect("random bytes");
            assert_ne!(first, second);
            assert!(first.starts_with("U2FsdGVkX1"), "{first}"); // "Salted__"
            assert_eq!(decrypt(cipher, &first, "passphrase").as_deref(), Ok("secret value"));
            assert_eq!(decrypt(cipher, &second, "passphrase").as_deref(), Ok("secret value"));
        }
    }

    /// CryptoJS gives empty text for each of these.
    #[test]
    fn input_which_was_never_encrypted_decrypts_to_empty_text() {
        assert_eq!(decrypt(Cipher::Aes, "", "password").as_deref(), Ok(""));
        // "Salted__" and a salt cut short : nothing is left to decrypt.
        assert_eq!(decrypt(Cipher::Aes, "U2FsdGVkX18BAgME", "password").as_deref(), Ok(""));
        assert_eq!(decrypt(Cipher::Aes, "U2FsdGVkX18BAgMEBQYHCA==", "password").as_deref(), Ok(""));
    }

    /// A wrong passphrase gives noise : empty text when the last byte "removes" everything, an error when what is
    /// left is not UTF-8. Both are what CryptoJS does, which of the two depends on the bytes.
    #[test]
    fn a_wrong_passphrase_never_gives_the_text() {
        let encrypted = encrypt_with_salt(Cipher::Aes, "hello world", "password", SALT);
        for passphrase in ["wrong", "Password", "password ", ""] {
            let result = decrypt(Cipher::Aes, &encrypted, passphrase);
            assert_ne!(result.as_deref(), Ok("hello world"), "{passphrase:?}");
        }
        assert_eq!(decrypt(Cipher::Aes, &encrypted, "wrong").as_deref(), Ok(""), "the vector CryptoJS was run on");
    }

    #[test]
    fn a_cut_ciphertext_is_processed_to_its_own_length() {
        let encrypted = encrypt_with_salt(Cipher::Aes, "hello world", "password", SALT);
        assert_eq!(
            decrypt(Cipher::Aes, &encrypted[..30], "password").as_deref(),
            Ok(""),
            "the vector CryptoJS was run on"
        );
    }

    #[test]
    fn base64_is_read_like_cryptojs() {
        assert_eq!(cryptojs_base64_decode("aGVsbG8="), b"hello");
        assert_eq!(cryptojs_base64_decode("aGVsbG8"), b"hello");
        assert_eq!(cryptojs_base64_decode("aGVsbG8=ignored"), b"hello");
        assert_eq!(cryptojs_base64_decode("aGVs"), b"hel");
        assert_eq!(cryptojs_base64_decode("a"), b"");
        assert_eq!(cryptojs_base64_decode(""), b"");
        // Characters outside the alphabet are zero bits, not skipped.
        assert_eq!(cryptojs_base64_decode("a!Vs"), [0x68, 0x05, 0x6c]);
        assert_eq!(cryptojs_base64_decode("é AA"), [0, 0, 0]);
    }

    #[test]
    fn key_and_iv_lengths() {
        for (cipher, key_len, iv_len) in [(Cipher::Aes, 32, 16), (Cipher::Rc4, 32, 0), (Cipher::TripleDes, 24, 8)] {
            let (key, iv) = derive_key_and_iv(cipher, b"password", SALT);
            assert_eq!((key.len(), iv.len()), (key_len, iv_len));
        }
        // The first block of the derivation is MD5(passphrase + salt).
        let (key, _) = derive_key_and_iv(Cipher::Aes, b"password", SALT);
        let mut hasher = Md5::new();
        hasher.update(b"password");
        hasher.update(SALT);
        assert_eq!(key[..16], hasher.finalize()[..]);
    }
}
