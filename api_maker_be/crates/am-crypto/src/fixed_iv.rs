//! Encryption which gives the same text for the same input : AES-256-CBC with a fixed IV.
//!
//! Used where an encrypted value has to be found again by its ciphertext (API Maker's own passwords and other
//! values encrypted with the `passDBEncryptDecrypt` setting). The key is the 32 bytes of that setting. The result is
//! the ciphertext as hex, with a letter substitution on top.

use aes::Aes256;
use cbc::cipher::block_padding::Pkcs7;
use cbc::cipher::{BlockModeDecrypt as _, BlockModeEncrypt as _, KeyIvInit as _};

use crate::dust;

const IV: &[u8; 16] = b"ttjE2YgyXdtT9o4g";

/// Why a value could not be encrypted or decrypted.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    /// The key is not 32 bytes long.
    #[error("Invalid key length")]
    InvalidKeyLength,
    /// The text is not a ciphertext of this key : its length or its padding is wrong.
    #[error("bad decrypt")]
    BadDecrypt,
}

/// Encrypts `text` with a 32 byte key.
///
/// # Errors
///
/// [`Error::InvalidKeyLength`] when the key is not 32 bytes long.
pub fn encrypt(text: &str, key: &str) -> Result<String, Error> {
    let encryptor =
        cbc::Encryptor::<Aes256>::new_from_slices(key.as_bytes(), IV).map_err(|_| Error::InvalidKeyLength)?;
    let ciphertext = encryptor.encrypt_padded_vec::<Pkcs7>(text.as_bytes());
    Ok(dust::add(&hex::encode(ciphertext)))
}

/// Decrypts text made by [`encrypt`]. Bytes which are not UTF-8 come back as replacement characters.
///
/// A value of the second format ([`crate::v2`], sealed with the same secret for [`crate::v2::STORED`]) is opened as
/// what it is : whoever reads what API Maker keeps encrypted reads both, whichever wrote it. No text of
/// [`encrypt`] begins as such a value does (see the tests).
///
/// # Errors
///
/// [`Error::InvalidKeyLength`] when the key is not 32 bytes long, [`Error::BadDecrypt`] when the text was not
/// encrypted with this key, or is a sealed value which was changed.
pub fn decrypt(encrypted: &str, key: &str) -> Result<String, Error> {
    if crate::v2::is(encrypted) {
        return crate::v2::open(encrypted, key, crate::v2::STORED).map_err(|_| Error::BadDecrypt);
    }
    let decryptor =
        cbc::Decryptor::<Aes256>::new_from_slices(key.as_bytes(), IV).map_err(|_| Error::InvalidKeyLength)?;
    let ciphertext = lenient_hex_decode(&dust::remove(encrypted));
    let plaintext = decryptor.decrypt_padded_vec::<Pkcs7>(&ciphertext).map_err(|_| Error::BadDecrypt)?;
    Ok(String::from_utf8_lossy(&plaintext).into_owned())
}

/// Hex the way `Buffer.from(text, 'hex')` reads it : pairs of digits up to the first pair which is not hex.
fn lenient_hex_decode(text: &str) -> Vec<u8> {
    let (pairs, _odd_last_digit) = text.as_bytes().as_chunks::<2>();
    pairs
        .iter()
        .map_while(|[high, low]| {
            let high = char::from(*high).to_digit(16)?;
            let low = char::from(*low).to_digit(16)?;
            u8::try_from(high << 4 | low).ok()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = "0123456789abcdef0123456789abcdef";

    /// Outputs of `EncryptionUtilsAM.getEncryptedStringAESConstant` of the Node.js backend.
    #[test]
    fn encrypts_like_node() {
        assert_eq!(encrypt("hello world", KEY).as_deref(), Ok("uX9jqNKPxVIJK6{g2afnPnp8/QQn6Or6"));
        assert_eq!(
            encrypt("The quick brown fox jumps over the lazy dog ✓ 0123456789", KEY).as_deref(),
            Ok(
                "uZ7aokKQl(I^L,Vf8,KCFefb<fXpcZv5U0u6bpQk@HJT3RPb8GhAdPq<BPu5lzuK0aalpPb(+RHqCQ93RUFxf>cXmM1Gu6W8u6kpSgYSPV9{Fb>gMAyPz,MJl2jch!vs"
            )
        );
    }

    #[test]
    fn decrypts_what_node_encrypted() {
        assert_eq!(decrypt("uX9jqNKPxVIJK6{g2afnPnp8/QQn6Or6", KEY).as_deref(), Ok("hello world"));
        assert_eq!(
            decrypt(
                "uZ7aokKQl(I^L,Vf8,KCFefb<fXpcZv5U0u6bpQk@HJT3RPb8GhAdPq<BPu5lzuK0aalpPb(+RHqCQ93RUFxf>cXmM1Gu6W8u6kpSgYSPV9{Fb>gMAyPz,MJl2jch!vs",
                KEY
            )
            .as_deref(),
            Ok("The quick brown fox jumps over the lazy dog ✓ 0123456789")
        );
    }

    #[test]
    fn a_value_of_the_second_format_is_opened_as_what_it_is() {
        let sealed = crate::v2::seal_same("hello world", KEY, crate::v2::STORED).expect("sealed");
        assert_eq!(decrypt(&sealed, KEY).as_deref(), Ok("hello world"));
        let anew = crate::v2::seal("hello world", KEY, crate::v2::STORED).expect("sealed");
        assert_eq!(decrypt(&anew, KEY).as_deref(), Ok("hello world"));
        // The secret of that format is of any length : a key the first format refuses still opens it.
        let short = crate::v2::seal_same("x", "short", crate::v2::STORED).expect("sealed");
        assert_eq!(decrypt(&short, "short").as_deref(), Ok("x"));
        assert_eq!(decrypt("uX9jqNKPxVIJK6{g2afnPnp8/QQn6Or6", "short"), Err(Error::InvalidKeyLength));
        // One which was changed, one of another secret, one sealed for something else : none is read as anything.
        let mut changed = sealed.clone();
        changed.pop();
        changed.push(if sealed.ends_with('A') { 'B' } else { 'A' });
        assert_eq!(decrypt(&changed, KEY), Err(Error::BadDecrypt));
        assert_eq!(decrypt(&sealed, "another key of thirty two bytes!"), Err(Error::BadDecrypt));
        let other = crate::v2::seal_same("hello world", KEY, crate::v2::PASSPHRASE).expect("sealed");
        assert_eq!(decrypt(&other, KEY), Err(Error::BadDecrypt));
        assert_eq!(decrypt("v2:", KEY), Err(Error::BadDecrypt));
    }

    /// The first letter of what [`encrypt`] writes is the one the substitution makes of a hexadecimal digit, and
    /// `v` is none of them : no value of the first format is taken for one of the second.
    #[test]
    fn no_text_of_the_first_format_begins_as_one_of_the_second() {
        let firsts: Vec<String> = "0123456789abcdef".chars().map(|digit| dust::add(&digit.to_string())).collect();
        assert!(firsts.iter().all(|first| first.len() == 1 && first != "v"), "{firsts:?}");
        for length in 0..200 {
            let text: String = (0..length).map(|at| char::from(b' ' + ((at * 7 + length) % 95) as u8)).collect();
            let encrypted = encrypt(&text, KEY).expect("valid key");
            assert!(!crate::v2::is(&encrypted), "{encrypted}");
            assert_eq!(decrypt(&encrypted, KEY).as_deref(), Ok(text.as_str()));
        }
    }

    #[test]
    fn the_same_input_always_gives_the_same_text() {
        assert_eq!(encrypt("value", KEY), encrypt("value", KEY));
        assert_ne!(encrypt("value", KEY), encrypt("value2", KEY));
        assert_eq!(decrypt(&encrypt("", KEY).expect("valid key"), KEY).as_deref(), Ok(""));
    }

    #[test]
    fn the_key_must_be_32_bytes() {
        assert_eq!(encrypt("value", "short"), Err(Error::InvalidKeyLength));
        assert_eq!(decrypt("uX9jqNKPxVIJK6{g2afnPnp8/QQn6Or6", "short"), Err(Error::InvalidKeyLength));
        assert_eq!(encrypt("value", &"k".repeat(33)), Err(Error::InvalidKeyLength));
    }

    #[test]
    fn text_of_another_key_or_no_ciphertext_at_all_is_refused() {
        let other_key = "abcdef0123456789abcdef0123456789";
        let encrypted = encrypt("hello world", KEY).expect("valid key");
        assert_eq!(decrypt(&encrypted, other_key), Err(Error::BadDecrypt));
        assert_eq!(decrypt("", KEY), Err(Error::BadDecrypt));
        assert_eq!(decrypt("plain text", KEY), Err(Error::BadDecrypt));
        assert_eq!(decrypt(&encrypted[..10], KEY), Err(Error::BadDecrypt));
    }

    #[test]
    fn hex_stops_at_the_first_pair_which_is_not_hex() {
        assert_eq!(lenient_hex_decode("0aFFzz11"), [0x0a, 0xff]);
        assert_eq!(lenient_hex_decode("0a1"), [0x0a]);
        assert_eq!(lenient_hex_decode(""), [] as [u8; 0]);
        assert_eq!(lenient_hex_decode("é0"), [] as [u8; 0]);
    }
}
