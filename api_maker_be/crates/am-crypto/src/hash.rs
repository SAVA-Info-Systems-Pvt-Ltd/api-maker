//! Hashes, and keyed hashes.

use hmac::{Hmac, KeyInit as _, Mac as _};
use sha2::Sha256;

/// The digest of `data` by a hash of Node.js, named as `crypto.createHash` names it in small letters without `-`
/// (`md5`, `sha1`, `sha256`, `sha384`, `sha512`) : keyed with `key` when one is given (`crypto.createHmac`). `None`
/// for a hash which is none of these.
#[must_use]
pub fn digest(algorithm: &str, key: Option<&[u8]>, data: &[u8]) -> Option<Vec<u8>> {
    /// The digest of one hash, keyed or not.
    macro_rules! of {
        ($hash:ty) => {
            match key {
                // HMAC takes keys of any length, so this never fails.
                Some(key) => Hmac::<$hash>::new_from_slice(key).ok().map(|mut mac| {
                    mac.update(data);
                    mac.finalize().into_bytes().to_vec()
                }),
                None => Some(<$hash as sha2::Digest>::digest(data).to_vec()),
            }
        };
    }
    match algorithm {
        "md5" => of!(md5::Md5),
        "sha1" => of!(sha1::Sha1),
        "sha256" => of!(Sha256),
        "sha384" => of!(sha2::Sha384),
        "sha512" => of!(sha2::Sha512),
        _ => None,
    }
}

/// HMAC-SHA256 of `data` under `key`, as lowercase hex : what a schema field with `hashing` stores.
#[must_use]
pub fn hmac_sha256_hex(key: &[u8], data: &[u8]) -> String {
    // HMAC takes keys of any length, so this never fails.
    let Ok(mut mac) = Hmac::<Sha256>::new_from_slice(key) else {
        return String::new();
    };
    mac.update(data);
    hex::encode(mac.finalize().into_bytes())
}

/// SHA-256 of `data`, as lowercase hex : `crypto.createHash('sha256').update(data).digest('hex')`.
#[must_use]
pub fn sha256_hex(data: &[u8]) -> String {
    use sha2::Digest as _;
    hex::encode(Sha256::digest(data))
}

/// SHA-1 of `data`, as lowercase hex : `crypto.createHash('sha1').update(data).digest('hex')`.
#[must_use]
pub fn sha1_hex(data: &[u8]) -> String {
    use sha1::Digest as _;
    hex::encode(sha1::Sha1::digest(data))
}

/// Whether two secrets are the same (a password, a token, a code), found in a time which says nothing about them :
/// neither where they differ, nor how long either is. Their SHA-256 digests are compared, every byte of both
/// (`crypto.timingSafeEqual` over two digests), where `==` stops at the first byte which differs and so tells
/// someone who can measure it how much of a guess was right.
#[must_use]
pub fn same_secret(first: &[u8], second: &[u8]) -> bool {
    use sha2::Digest as _;
    use subtle::ConstantTimeEq as _;
    bool::from(Sha256::digest(first).ct_eq(&Sha256::digest(second)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha1_matches_node() {
        assert_eq!(sha1_hex(b"abc"), "a9993e364706816aba3e25717850c26c9cd0d89d");
    }

    #[test]
    fn sha256_matches_node() {
        assert_eq!(sha256_hex(b""), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
        assert_eq!(sha256_hex(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }

    #[test]
    fn secrets_are_the_same_only_when_every_byte_is() {
        assert!(same_secret(b"the password", b"the password"));
        assert!(same_secret(b"", b""));
        for (first, second) in [
            (&b"the password"[..], &b"the passwore"[..]),
            (b"the password", b"The password"),
            (b"the password", b"the password "),
            (b"the password", b"the passwor"),
            (b"the password", b""),
            (b"", b"\0"),
            (b"a\0b", b"a"),
        ] {
            assert!(!same_secret(first, second), "{first:?} / {second:?}");
            assert!(!same_secret(second, first), "{second:?} / {first:?}");
        }
        // Bytes which are no text are compared as they are.
        assert!(same_secret(&[0xff, 0x00, 0xfe], &[0xff, 0x00, 0xfe]));
        assert!(!same_secret(&[0xff, 0x00, 0xfe], &[0xff, 0x00, 0xff]));
    }

    /// `crypto.createHmac('sha256', key).update(data).digest('hex')`.
    #[test]
    fn matches_node() {
        assert_eq!(
            hmac_sha256_hex(b"my-nonce", b"hello world"),
            "8e85bae2b8de842306d64d0089e80a30899f8fb41e612097c6fc953d0703922a"
        );
        assert_eq!(hmac_sha256_hex(b"k", b""), "8bb990c40a7d61cb97597a942125025be50ac8beb74436e3735b98893a7f6620");
    }

    /// `crypto.createHash(name).update('abc').digest('hex')` and `crypto.createHmac(name, 'k').update('abc').digest('hex')`
    /// of Node.js 22.
    #[test]
    fn digests_match_node() {
        let hex_of =
            |algorithm: &str, key: Option<&[u8]>| digest(algorithm, key, b"abc").map(hex::encode).unwrap_or_default();
        assert_eq!(hex_of("md5", None), "900150983cd24fb0d6963f7d28e17f72");
        assert_eq!(hex_of("sha1", None), "a9993e364706816aba3e25717850c26c9cd0d89d");
        assert_eq!(hex_of("sha256", None), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert_eq!(
            hex_of("sha384", None),
            "cb00753f45a35e8bb5a03d699ac65007272c32ab0eded1631a8b605a43ff5bed8086072ba1e7cc2358baeca134c825a7"
        );
        assert_eq!(
            hex_of("sha512", None),
            "ddaf35a193617abacc417349ae20413112e6fa4e89a97ea20a9eeee64b55d39a2192992a274fc1a836ba3c23a3feebbd454d4423643ce80e2a9ac94fa54ca49f"
        );
        assert_eq!(hex_of("md5", Some(b"k")), "75972c9c6569f2f407752ddb02ac79de");
        assert_eq!(hex_of("sha1", Some(b"k")), "f9bef091fe00d9f5128593836dba99e193f08174");
        assert_eq!(hex_of("sha256", Some(b"k")), "342e519ce0ad6c03a36b98eeb3f1d130db4813b9df4d1160eda488d712dc78ee");
        assert_eq!(
            hex_of("sha512", Some(b"k")),
            "bb9ec7701f7de8a362d775b9bfcb61a474bf8bf69d5dbee0689a4b284bc59a54ffd1cfdc05151759afd97ffd1a255b3849ce775ea4be799a65e6a19ac97e2ade"
        );
        assert_eq!(
            digest("sha256", Some(b"my-nonce"), b"hello world").map(hex::encode).as_deref(),
            Some(hmac_sha256_hex(b"my-nonce", b"hello world").as_str())
        );
        // A hash which is none of them.
        assert_eq!(digest("whirlpool", None, b"abc"), None);
        assert_eq!(digest("SHA256", None, b"abc"), None, "named in small letters");
    }

    #[test]
    fn keys_longer_than_a_block_are_accepted() {
        let key = [7_u8; 200];
        assert_eq!(hmac_sha256_hex(&key, b"x").len(), 64);
    }
}
