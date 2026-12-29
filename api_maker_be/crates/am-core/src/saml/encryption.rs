//! An assertion which was encrypted for the service provider (XML Encryption) : its key wrapped with RSA-OAEP, itself
//! written with AES in CBC or GCM. (RSA with the padding of version 1.5 is not taken : who may ask often enough reads
//! such a key.)

use am_crypto::saml_key::{Hash, SamlKey, open_cbc, open_gcm};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;

use super::xml::{self, Element};
use super::{Refused, refused, signature};

const XENC: &str = "http://www.w3.org/2001/04/xmlenc#";
const XENC11: &str = "http://www.w3.org/2009/xmlenc11#";

/// The bytes of the `CipherValue` of an element.
fn cipher_value(element: &Element) -> Result<Vec<u8>, Refused> {
    let value = element.child(XENC, "CipherData").and_then(|data| data.child(XENC, "CipherValue"));
    let value = value.ok_or_else(|| refused("the encrypted assertion has no CipherValue"))?;
    let compact: String = value.text().chars().filter(|letter| !letter.is_whitespace()).collect();
    STANDARD.decode(compact).map_err(|_| refused("a CipherValue is not Base64"))
}

/// The algorithm an element names in its `EncryptionMethod`.
fn method(element: &Element) -> Result<(&Element, &str), Refused> {
    let method = element.child(XENC, "EncryptionMethod").ok_or_else(|| refused("no EncryptionMethod"))?;
    Ok((method, method.attribute("Algorithm").unwrap_or_default()))
}

/// The hash an address of an algorithm ends with (`…#sha256`, `…#mgf1sha256`).
fn hash_of(algorithm: &str) -> Result<Hash, Refused> {
    let name = algorithm.rsplit('#').next().unwrap_or_default().trim_start_matches("mgf1");
    match name {
        "sha1" => Ok(Hash::Sha1),
        "sha256" => Ok(Hash::Sha256),
        "sha384" => Ok(Hash::Sha384),
        "sha512" => Ok(Hash::Sha512),
        _ => Err(refused(format!("the hash {algorithm} is not known here"))),
    }
}

/// The key an assertion was written with, unwrapped with one of the service's keys.
fn key_of(encrypted: &Element, keys: &[&SamlKey]) -> Result<Vec<u8>, Refused> {
    let wrapped = encrypted.descendants().into_iter().find(|element| element.is(XENC, "EncryptedKey"));
    let wrapped = wrapped.ok_or_else(|| refused("the encrypted assertion has no EncryptedKey"))?;
    let (method, algorithm) = method(wrapped)?;
    let named = |namespace: &str, local: &str| {
        method.child(namespace, local).and_then(|found| found.attribute("Algorithm")).map(hash_of).transpose()
    };
    let hash = named(signature::DSIG, "DigestMethod")?.unwrap_or(Hash::Sha1);
    let mask = match algorithm.strip_prefix(XENC).or_else(|| algorithm.strip_prefix(XENC11)) {
        Some("rsa-oaep-mgf1p") => Hash::Sha1,
        Some("rsa-oaep") => named(XENC11, "MGF")?.unwrap_or(Hash::Sha1),
        _ => return Err(refused(format!("a key wrapped with {algorithm} is not taken"))),
    };
    let value = cipher_value(wrapped)?;
    let opened = keys.iter().find_map(|key| key.unwrap(&value, hash, mask));
    opened.ok_or_else(|| refused("the assertion is encrypted for another key"))
}

/// The assertion inside an `EncryptedAssertion`.
///
/// # Errors
///
/// One which is encrypted for somebody else, or in a way which is not known here.
pub(super) fn assertion_of(encrypted: &Element, keys: &[&SamlKey]) -> Result<Element, Refused> {
    let data = encrypted.child(XENC, "EncryptedData").ok_or_else(|| refused("no EncryptedData"))?;
    let (_, algorithm) = method(data)?;
    let (length, gcm) = match algorithm.strip_prefix(XENC).or_else(|| algorithm.strip_prefix(XENC11)) {
        Some("aes128-cbc") => (16, false),
        Some("aes192-cbc") => (24, false),
        Some("aes256-cbc") => (32, false),
        Some("aes128-gcm") => (16, true),
        Some("aes256-gcm") => (32, true),
        _ => return Err(refused(format!("an assertion encrypted with {algorithm} is not taken"))),
    };
    let key = key_of(encrypted, keys)?;
    let written = cipher_value(data)?;
    let opened = if key.len() != length {
        None
    } else if gcm {
        open_gcm(&key, &written)
    } else {
        open_cbc(&key, &written)
    };
    let text = opened.and_then(|opened| String::from_utf8(opened).ok());
    let text = text.ok_or_else(|| refused("the encrypted assertion could not be opened"))?;
    xml::parse(&text).map_err(|error| refused(error.to_string()))
}
