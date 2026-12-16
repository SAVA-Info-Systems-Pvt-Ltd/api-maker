//! Values of the settings kept encrypted (`EncDecEnvUtils`) : a connection string, a password of Redis, the
//! settings of Redis as a whole, written as RSA-OAEP (SHA-256) with the key pair API Maker is delivered with, in
//! Base64. A value which does not decrypt is a plain value : the Node.js backend tries every such setting and
//! keeps it as it is when that fails.
//!
//! The keys are kept the way the Node.js backend keeps them : each line of their PEM encrypted with a passphrase
//! (`CryptoJS.AES`), so that the text of the program does not show them.
//!
//! **This hides a value, it does not protect it.** The private key and the passphrase of its lines are in every
//! copy of the program, of this backend and of the Node.js one : whoever has the program reads every value which was
//! encrypted with it. It keeps a connection string from showing as it is in a `.env` file, in a terminal or on a
//! shared screen, and that is all it is for. What protects such a value is who may read the file (the user of the
//! service only, `0600`), or a store of secrets of the platform the server runs on. A key of the installation (made
//! when it is installed, kept apart from the program) is what would make this more : the format of the Node.js
//! backend has none, and is kept as it is for the `.env` files there are.
//!
//! The decryption is RSA of the `rsa` crate 0.10 : its arithmetic is constant-time and a decryption is blinded with
//! a random number of the system, which closes RUSTSEC-2023-0071 of 0.9 (how long a decryption took said something
//! of the key, to who measured many of them from outside).

use std::sync::LazyLock;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use rsa::pkcs8::{DecodePrivateKey as _, DecodePublicKey as _};
use rsa::{PrivateKey, PublicKey};

use crate::passphrase::{self, Cipher};

/// The passphrase the lines of the keys are encrypted with.
const LINES_PASSPHRASE: &str =
    "nYBoh4xY7c5emqrpEqhrNxe0blYho829l2F6eU9l9eBUwgAGrEf84jLaWxBQLpKKpGGRZ0yHyJ65PvaNzC2dFA==";

const PUBLIC: [&str; 9] = [
    "U2FsdGVkX1/eoSy4CTi7jTDAESQOr3r/dcdvqTEkrqmeL/kjSvbOAxeV+WNMIPa8",
    "U2FsdGVkX1+l2quO4ntbxf7wOFK7U1nBNhaWwYPm4QeoSz6/++ZljQaJZkYsIi85OxeTQvkIJ5ONsjluVLip9zDuEx3xFIyKBkwqdiwqzsjsMpYp58b4eZh0AYwZVQKJ",
    "U2FsdGVkX18V4jviKHq0MD4uswKWIbpKUnhQ5iElhTUr84ghowjYQW2Wh9ZHglBR0Vf4JQhkX/LMUmn4b3GcS2uIFIfSRa4esEdtTHKxbfiy0YIGMfRIP78Y0388ta0C",
    "U2FsdGVkX18b0++SyGU7MI//EkTg5aunGWwO+IP7JO2jEfhN1/2w4n63wvU9NfSbYfv5c5GUiJlJnFw6jFE6gUDSirwqxhxd0sHKr+soB7XOqJo9/g0o7M4Bxk5NYMDr",
    "U2FsdGVkX18ERNvuM5LdViKsToUzVyKp+PgMWa5wUQBlNaWNsRej80TQ+UMf37zwM9YAomMpCNIDCXrFDOZf58MkAzG/Awau4oMGqrolQQj6nj6/M+qMHjiveHvVsKq5",
    "U2FsdGVkX1+vum45Kdll8VGRciMnHOeBeWz8IpcEGmNwd+GYcu5wxUAv9TWv8CcLLrMeqwH6Bczi7/6sLhqCVuUmyfM26iPeIyy2a7GvMbVQuzKuuPmpxyA81f3tKBOP",
    "U2FsdGVkX188NoHK5CWmHNGSnGn+Hm0X3IzhLR6SlgMcSe9w1/oZCcNWMnGkoukFaVRIAYZvtx/7F7vCj9vuxl3s9NdqYDvmDjCaG9RUGmxKXBNYSZwVqhzFjq9iyQid",
    "U2FsdGVkX19rd7iWvzvk1o0dkW6lg0Pw4+QJQ1cHuo8=",
    "U2FsdGVkX1/I2hvAEX2fRjak90aBCsjSzIPWFKIfCAD0y+MKHKGifNWJP2LfPRci",
];
const PRIVATE: [&str; 28] = [
    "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",
];

/// A key as the text of its PEM, from its encrypted lines.
fn pem_of(lines: &[&str]) -> String {
    lines
        .iter()
        .map(|line| passphrase::decrypt(Cipher::Aes, line, LINES_PASSPHRASE).unwrap_or_default())
        .collect::<Vec<_>>()
        .join("\n")
}

static PUBLIC_KEY: LazyLock<Option<PublicKey>> =
    LazyLock::new(|| PublicKey::from_public_key_pem(&pem_of(&PUBLIC)).ok());
static PRIVATE_KEY: LazyLock<Option<PrivateKey>> = LazyLock::new(|| PrivateKey::from_pkcs8_pem(&pem_of(&PRIVATE)).ok());

/// A value encrypted for the settings (`EncDecEnvUtils.e`) : Base64 of RSA-OAEP with SHA-256. `None` when the
/// key can not be read or the value is too long for one block (the admin panel allows 190 characters).
#[must_use]
pub fn encrypt(plain: &[u8]) -> Option<String> {
    let key = PUBLIC_KEY.as_ref()?;
    let encrypted = key.oaep_encrypt::<rsa::sha2::Sha256>(plain).ok()?;
    Some(STANDARD.encode(encrypted))
}

/// A value of the settings as it is meant (`EncDecEnvUtils.d`) : what it decrypts to, `None` when it is no
/// value encrypted that way.
#[must_use]
pub fn decrypt(encrypted: &str) -> Option<String> {
    let key = PRIVATE_KEY.as_ref()?;
    let bytes = STANDARD.decode(encrypted.trim()).ok()?;
    let plain = key.oaep_decrypt::<rsa::sha2::Sha256>(&bytes).ok()?;
    String::from_utf8(plain).ok()
}

/// A value of the settings, decrypted when it is encrypted, else as it is (`try { d(value) } catch {}`).
#[must_use]
pub fn plain(value: &str) -> String {
    decrypt(value).unwrap_or_else(|| value.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Values the Node.js backend encrypted (`EncDecEnvUtils.e`).
    const FROM_NODE: [(&str, &str); 3] = [
        (
            "mongodb://user:pass@127.0.0.1:27017/am?authSource=admin",
            "CXAL+WuK2jgPvIax+K6b4jLa6XZUctNtySW0dLiDFO3pfzYO7Fuk26j2QzKbJGPvLcZ2EKt9CKY6aRwHciZuR++VUnWztAvsVIeBg7aMPF/eyHLpav9bIxNOKKzERfaGyD3KS0BfWllMP+bgs8QthI3vOWztaLxVqP+jOAL9QSaXYmNtvxXPDza5csjOnOJas22TAosV8ktnq/+01YVe00K47Cqrvh4egPoePN0OERctlrKBFWjetvRQFHWnXq1kW/qF/9bNel82s/4ncfTuX1JQCZUpbuAzkseYNJbW95NiuWC922gXI5UiQeGo+3Ks9b3i3sTx04lpryHwU1I83g==",
        ),
        (
            "redis-password",
            "dtYANSmT0gPZxUYS+mB3h35Ru8Zq6DBN2DlkQJfIixDrUY4rwHOV73A0oFx6c04+1DqPXLy4PTDy7oL83Ok2/0d9cZvDEvYaV6vOkKLl9vLuxVtV4VRdYIWKokIUylYgW4LPgEMBJUu2xnDR8BKSAcV0LrDlE+CJ+SXiW4xJH1kvR/IiQJgXkdvMOiTBOKBQjUzfq35UUTSmQL7SuhoNWY5DcdjAT+3dUQBp15BBiGMRTnJxGigzmTSmyVm39moVUbkjG5PNd+JMkKVQD5kBVXo6xh+9BYIJwAiowkapttrERlGBBfKly6PeC3M8PgofJFhgHUpnLB41ZEG7XxuRJg==",
        ),
        (
            "é ünï 😀",
            "Miwd+0hlFmluZ9FxGWavboqMr9Jzbgxt263z3OnDFig882cahr3y27iYs8VXZd4ODWD9Jx9DMZnSs6JVgGhl4amtp2EVSo2olmmWReIhFZdHQRgdfeU8lrPN8g5fHSY0Fx4ojGhIufM7drnuaxgEbccUfyK3DhITWeXwujV7JllBrpUwwvzvMuC13qkYuydHGnwKzqISvgmV4EBkl86XchXivtRokK7kkVvJ6qG21TBgtWUUy4SclsKtlybC3ZszUqmWMoDMzv6hZRjkVlKyaHMp7P7NHylyYXtoyqET5y31xZRouqCV0k7a2mpqF/6p0nt9KlLlqEWV9ZNO2AaCJA==",
        ),
    ];

    #[test]
    fn what_the_node_backend_encrypted_is_read() {
        for (plain, encrypted) in FROM_NODE {
            assert_eq!(decrypt(encrypted).as_deref(), Some(plain));
        }
    }

    #[test]
    fn what_is_encrypted_here_is_read_back() {
        let encrypted = encrypt(b"mongodb://127.0.0.1:27017/x").expect("encrypted");
        assert_ne!(encrypted, encrypt(b"mongodb://127.0.0.1:27017/x").expect("encrypted"), "OAEP is randomized");
        assert_eq!(decrypt(&encrypted).as_deref(), Some("mongodb://127.0.0.1:27017/x"));
    }

    #[test]
    fn a_plain_value_stays_as_it_is() {
        for value in ["mongodb://127.0.0.1:27017/am", "", "{nodes: []}", "abcd", "AAAA"] {
            assert_eq!(plain(value), value);
        }
    }
}
