//! The id of a git object : the SHA-1 of its kind, its length and its bytes.

use std::fmt;

use sha1::{Digest, Sha1};

/// The id of an object.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Oid(pub [u8; 20]);

impl Oid {
    /// The id which names no object (a ref which is not there, in a push).
    pub const ZERO: Self = Self([0; 20]);

    /// The id of the bytes of an object of a kind (`<kind> <length>\0<bytes>`).
    #[must_use]
    pub fn of(kind: &str, bytes: &[u8]) -> Self {
        let mut hasher = Sha1::new();
        hasher.update(kind.as_bytes());
        hasher.update(b" ");
        hasher.update(bytes.len().to_string().as_bytes());
        hasher.update([0]);
        hasher.update(bytes);
        Self(hasher.finalize().into())
    }

    /// The id written as 40 hexadecimal letters, `None` for what is not one.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        if text.len() != 40 {
            return None;
        }
        let mut bytes = [0_u8; 20];
        hex::decode_to_slice(text, &mut bytes).ok()?;
        Some(Self(bytes))
    }

    /// The id as the 20 bytes trees and packs hold.
    #[must_use]
    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        Some(Self(bytes.try_into().ok()?))
    }

    /// Whether this is [`Oid::ZERO`].
    #[must_use]
    pub fn is_zero(&self) -> bool {
        self.0 == [0; 20]
    }

    /// The 40 hexadecimal letters.
    #[must_use]
    pub fn to_hex(&self) -> String {
        hex::encode(self.0)
    }
}

impl fmt::Display for Oid {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.to_hex())
    }
}

impl fmt::Debug for Oid {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "Oid({})", self.to_hex())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_id_of_a_blob_is_the_one_git_gives() {
        // `printf 'hello\n' | git hash-object --stdin`
        assert_eq!(Oid::of("blob", b"hello\n").to_hex(), "ce013625030ba8dba906f756967f9e9ca394464a");
        // The empty tree.
        assert_eq!(Oid::of("tree", b"").to_hex(), "4b825dc642cb6eb9a060e54bf8d69288fbee4904");
        let parsed = Oid::parse("ce013625030ba8dba906f756967f9e9ca394464a").expect("an id");
        assert_eq!(parsed, Oid::of("blob", b"hello\n"));
        assert_eq!(Oid::parse("xyz"), None);
        assert!(Oid::ZERO.is_zero());
    }
}
