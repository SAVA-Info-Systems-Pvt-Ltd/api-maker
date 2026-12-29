//! What SAML asks of a key of RSA beside a signature with SHA-256 : to read an assertion which was encrypted for it
//! (XML Encryption : a key wrapped with RSA-OAEP, what it opens with AES in CBC or GCM), and to sign a request with
//! SHA-1, which some identity providers are set to expect. SHA-1 is good for nothing else : a request says who asks
//! where, and nobody is let in by it.

use aes::{Aes128, Aes192, Aes256};
use cbc::cipher::block_padding::NoPadding;
use cbc::cipher::{BlockModeDecrypt as _, KeyIvInit as _};
use rsa::PrivateKey;
use rsa::pkcs1::DecodeRsaPrivateKey as _;
use rsa::pkcs8::DecodePrivateKey as _;
use rsa::traits::Decryptor as _;

/// The hash of a padding of RSA-OAEP, and of its mask.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hash {
    /// SHA-1, what the mask of the first version always is.
    Sha1,
    /// SHA-256.
    Sha256,
    /// SHA-384.
    Sha384,
    /// SHA-512.
    Sha512,
}

/// A private key of RSA.
pub struct SamlKey(PrivateKey);

impl std::fmt::Debug for SamlKey {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("SamlKey")
    }
}

impl SamlKey {
    /// A key in DER : PKCS#8, or PKCS#1. `None` for anything else.
    #[must_use]
    pub fn from_der(der: &[u8]) -> Option<Self> {
        PrivateKey::from_pkcs8_der(der).ok().or_else(|| PrivateKey::from_pkcs1_der(der).ok()).map(Self)
    }

    /// A signature with SHA-1 (`http://www.w3.org/2000/09/xmldsig#rsa-sha1`).
    #[must_use]
    pub fn sign_sha1(&self, message: &[u8]) -> Option<Vec<u8>> {
        self.0.pkcs1v15_sign::<sha1::Sha1>(message).ok()
    }

    /// Opens what was wrapped for this key with RSA-OAEP.
    #[must_use]
    pub fn unwrap(&self, wrapped: &[u8], hash: Hash, mask: Hash) -> Option<Vec<u8>> {
        macro_rules! opened {
            ($hash:ty) => {
                match mask {
                    Hash::Sha1 => self.opened::<$hash, sha1::Sha1>(wrapped),
                    Hash::Sha256 => self.opened::<$hash, sha2::Sha256>(wrapped),
                    Hash::Sha384 => self.opened::<$hash, sha2::Sha384>(wrapped),
                    Hash::Sha512 => self.opened::<$hash, sha2::Sha512>(wrapped),
                }
            };
        }
        match hash {
            Hash::Sha1 => opened!(sha1::Sha1),
            Hash::Sha256 => opened!(sha2::Sha256),
            Hash::Sha384 => opened!(sha2::Sha384),
            Hash::Sha512 => opened!(sha2::Sha512),
        }
    }

    fn opened<D, M>(&self, wrapped: &[u8]) -> Option<Vec<u8>>
    where
        rsa::oaep::DecryptingKey<D, M>: rsa::traits::Decryptor,
        D: sha2::Digest,
        M: sha2::Digest + sha2::digest::FixedOutputReset,
    {
        rsa::oaep::DecryptingKey::<D, M>::new(self.0.clone()).decrypt(wrapped).ok()
    }
}

/// Wraps a key for the owner of a public key (PKCS#1) with RSA-OAEP and SHA-1, as an identity provider does.
#[must_use]
pub fn wrap(public: &[u8], key: &[u8]) -> Option<Vec<u8>> {
    use rsa::pkcs1::DecodeRsaPublicKey as _;
    rsa::PublicKey::from_pkcs1_der(public).ok()?.oaep_encrypt::<sha1::Sha1>(key).ok()
}

/// Opens what XML Encryption wrote with AES in CBC (128, 192 or 256 bits by the length of the key) : the vector before it,
/// and in its last byte how many bytes were added at the end.
#[must_use]
pub fn open_cbc(key: &[u8], written: &[u8]) -> Option<Vec<u8>> {
    let (vector, body) = written.split_at_checked(16)?;
    let mut opened = match key.len() {
        16 => cbc::Decryptor::<Aes128>::new_from_slices(key, vector).ok()?.decrypt_padded_vec::<NoPadding>(body),
        24 => cbc::Decryptor::<Aes192>::new_from_slices(key, vector).ok()?.decrypt_padded_vec::<NoPadding>(body),
        32 => cbc::Decryptor::<Aes256>::new_from_slices(key, vector).ok()?.decrypt_padded_vec::<NoPadding>(body),
        _ => return None,
    }
    .ok()?;
    let added = usize::from(*opened.last()?);
    if added == 0 || added > 16 || added > opened.len() {
        return None;
    }
    opened.truncate(opened.len() - added);
    Some(opened)
}

/// Opens what XML Encryption wrote with AES in GCM (128 or 256 bits by the length of the key) : 12 bytes before it, its tag
/// after it.
#[must_use]
pub fn open_gcm(key: &[u8], written: &[u8]) -> Option<Vec<u8>> {
    use ring::aead::{AES_128_GCM, AES_256_GCM, Aad, LessSafeKey, Nonce, UnboundKey};
    let algorithm = match key.len() {
        16 => &AES_128_GCM,
        32 => &AES_256_GCM,
        _ => return None,
    };
    let (nonce, body) = written.split_at_checked(12)?;
    let key = LessSafeKey::new(UnboundKey::new(algorithm, key).ok()?);
    let mut body = body.to_vec();
    let length = key.open_in_place(Nonce::try_assume_unique_for_key(nonce).ok()?, Aad::empty(), &mut body).ok()?.len();
    body.truncate(length);
    Some(body)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rsa::Generate as _;

    #[test]
    fn what_was_wrapped_for_a_key_is_opened_by_it_alone() {
        use rsa::pkcs8::EncodePrivateKey as _;
        let mut random = rsa::rand_core::UnwrapErr(getrandom::SysRng);
        let made = PrivateKey::generate_from_rng(&mut random);
        let der = made.to_pkcs8_der().unwrap();
        let key = SamlKey::from_der(der.as_bytes()).unwrap();
        let wrapped = made.as_public_key().oaep_encrypt::<sha1::Sha1>(b"sixteen bytes ..").unwrap();
        assert_eq!(key.unwrap(&wrapped, Hash::Sha1, Hash::Sha1).as_deref(), Some(&b"sixteen bytes .."[..]));
        assert_eq!(key.unwrap(&wrapped, Hash::Sha256, Hash::Sha1), None);
        let wrapped = made.as_public_key().oaep_encrypt::<sha2::Sha256>(b"x").unwrap();
        assert_eq!(key.unwrap(&wrapped, Hash::Sha256, Hash::Sha256).as_deref(), Some(&b"x"[..]));
        let signature = key.sign_sha1(b"a request").unwrap();
        assert!(made.as_public_key().pkcs1v15_verify::<sha1::Sha1>(b"a request", &signature).is_ok());
        assert!(SamlKey::from_der(b"no key").is_none());
        assert_eq!(format!("{key:?}"), "SamlKey", "never the key itself");
    }

    #[test]
    fn the_two_ways_of_aes_are_read() {
        use cbc::cipher::BlockModeEncrypt as _;
        // The padding of XML Encryption : any bytes, the last one says how many.
        let mut padded = b"<a>an assertion</a>".to_vec();
        padded.extend([9; 12]);
        padded.push(13);
        let (key, vector) = ([7_u8; 32], [1_u8; 16]);
        let mut written = vector.to_vec();
        written.extend(
            cbc::Encryptor::<Aes256>::new_from_slices(&key, &vector).unwrap().encrypt_padded_vec::<NoPadding>(&padded),
        );
        assert_eq!(open_cbc(&key, &written).as_deref(), Some(&b"<a>an assertion</a>"[..]));
        assert_eq!(open_cbc(&[8; 32], &written), None);
        assert_eq!(open_cbc(&key, &written[..20]), None);
        assert_eq!(open_cbc(b"short", &written), None);
        use ring::aead::{AES_128_GCM, Aad, LessSafeKey, Nonce, UnboundKey};
        let sealing = LessSafeKey::new(UnboundKey::new(&AES_128_GCM, &[3; 16]).unwrap());
        let mut body = b"hello".to_vec();
        sealing.seal_in_place_append_tag(Nonce::assume_unique_for_key([2; 12]), Aad::empty(), &mut body).unwrap();
        let mut written = vec![2_u8; 12];
        written.extend(body);
        assert_eq!(open_gcm(&[3; 16], &written).as_deref(), Some(&b"hello"[..]));
        *written.last_mut().unwrap() ^= 1;
        assert_eq!(open_gcm(&[3; 16], &written), None, "changed on the way");
    }
}
