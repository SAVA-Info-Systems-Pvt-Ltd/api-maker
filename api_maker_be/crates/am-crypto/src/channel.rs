//! The encrypted channel between the admin panel and the backend (`am-sc1`).
//!
//! The browser and the server agree on a key for each session, from keys made for that session only (ECDH on
//! P-256), so nothing either of them was built or configured with opens what they say to each other :
//!
//! 1. The browser sends its public key. The server answers with its own public key and a ticket. Both derive the
//!    key of the session from the shared secret of ECDH : HKDF-SHA256, the salt being both public keys (the one of
//!    the browser first), the info [`SESSION_INFO`].
//! 2. Every message is AES-256-GCM with that key : a nonce of 12 random bytes, then the ciphertext with its tag of
//!    16 bytes. The additional data names what the message is, so that no message can be taken for another one.
//! 3. The server keeps nothing : the ticket is the key of the session with the time it ends, sealed with a key
//!    derived from a secret of the installation ([`Tickets`]). Every process of the installation opens it.
//!
//! What the messages hold (a request, an answer, a frame of a web socket) is the business of the server. The
//! browser does the same with Web Crypto (`ECDH` / `HKDF` / `AES-GCM`).

use base64::Engine as _;
use base64::engine::DecodePaddingMode;
use base64::engine::general_purpose::{GeneralPurpose, GeneralPurposeConfig};
use ring::rand::SecureRandom as _;
use ring::{aead, agreement, hkdf, rand};

/// Bytes of a public key of P-256, uncompressed : `0x04`, then x and y.
pub const PUBLIC_KEY_LEN: usize = 65;
/// Bytes of the nonce in front of every sealed message.
pub const NONCE_LEN: usize = aead::NONCE_LEN;
/// Bytes of the tag at the end of every sealed message.
pub const TAG_LEN: usize = 16;
/// Bytes of a key of AES-256.
const KEY_LEN: usize = 32;

/// The info of HKDF for the key of a session.
pub const SESSION_INFO: &[u8] = b"am-sc1 session key";
/// What the name of a session is derived with from its key.
const SESSION_ID: &[u8] = b"am-sc1 session id";
/// Bytes of the name of a session.
pub const SESSION_ID_LEN: usize = 16;
/// The salt and the info of HKDF for the key of the tickets, and what a ticket is sealed as.
const TICKET_SALT: &[u8] = b"am-sc1 ticket salt";
const TICKET_INFO: &[u8] = b"am-sc1 ticket key";
const TICKET_AAD: &[u8] = b"am-sc1 ticket";
/// The first byte of what a ticket holds : the version of its layout.
const TICKET_VERSION: u8 = 1;
/// Bytes of what a ticket holds : its version, the second it ends at, the key of the session.
const TICKET_LEN: usize = 1 + 8 + KEY_LEN;

/// Why the channel can not do what it is asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ChannelError {
    /// The public key of the other side is no point of P-256.
    #[error("the public key is not a valid uncompressed point of P-256")]
    PublicKey,
    /// The system gave no random bytes.
    #[error("no random bytes could be read")]
    Random,
    /// A sealed message which is not one of this session, or which was changed.
    #[error("the message can not be opened with the key of the session")]
    Unreadable,
    /// A ticket which was not made by this installation, or was changed.
    #[error("the ticket is not one of this installation")]
    Ticket,
    /// A ticket whose session is over.
    #[error("the session of the ticket is over")]
    Expired,
}

/// Base64 of URLs : written without padding, read with it or without.
const URL_SAFE_NO_PAD_INDIFFERENT: GeneralPurpose = GeneralPurpose::new(
    &base64::alphabet::URL_SAFE,
    GeneralPurposeConfig::new().with_encode_padding(false).with_decode_padding_mode(DecodePaddingMode::Indifferent),
);

/// Bytes as the channel writes them in JSON, headers and query strings : Base64 of URLs, without padding.
#[must_use]
pub fn encode(bytes: &[u8]) -> String {
    URL_SAFE_NO_PAD_INDIFFERENT.encode(bytes)
}

/// The bytes of [`encode`]d text. Padding is taken as well as left out.
///
/// # Errors
///
/// When the text is no Base64 of URLs.
pub fn decode(text: &str) -> Result<Vec<u8>, ChannelError> {
    URL_SAFE_NO_PAD_INDIFFERENT.decode(text.trim()).map_err(|_| ChannelError::Unreadable)
}

/// The key of one session : what seals and opens its messages.
#[derive(Clone)]
pub struct SessionKey {
    bytes: [u8; KEY_LEN],
    key: aead::LessSafeKey,
}

impl std::fmt::Debug for SessionKey {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("SessionKey(..)")
    }
}

/// A message opened : the nonce it was sealed with, and what it holds.
#[derive(Debug)]
pub struct Opened {
    /// The nonce of the message : an answer names it in its additional data.
    pub nonce: [u8; NONCE_LEN],
    /// What the message holds.
    pub plain: Vec<u8>,
}

impl SessionKey {
    /// The key of these bytes.
    ///
    /// # Errors
    ///
    /// Never for 32 bytes; the error of the library otherwise.
    pub fn from_bytes(bytes: [u8; KEY_LEN]) -> Result<Self, ChannelError> {
        let unbound = aead::UnboundKey::new(&aead::AES_256_GCM, &bytes).map_err(|_| ChannelError::Unreadable)?;
        Ok(Self { bytes, key: aead::LessSafeKey::new(unbound) })
    }

    /// The name of the session : the same for every message of it, another one for every other session, and
    /// nothing of the key can be read from it (the first bytes of SHA-256 of a label and the key). What a server
    /// keeps about a session (the requests it saw of it) is kept under it.
    #[must_use]
    pub fn id(&self) -> [u8; SESSION_ID_LEN] {
        use sha2::Digest as _;
        let digest = sha2::Sha256::new().chain_update(SESSION_ID).chain_update(self.bytes).finalize();
        let mut id = [0_u8; SESSION_ID_LEN];
        id.copy_from_slice(&digest[..SESSION_ID_LEN]);
        id
    }

    /// A value of the session for `label`, which both sides compute and nobody else can : HMAC-SHA256 of the label
    /// with the key of the session. Nothing of the key can be read from it, and another label gives another value. A
    /// proof bound to it (the local client proves it knows the sync token with it) is worth nothing in another
    /// session : who stands between the two sides has a session with each, and no key of either.
    #[must_use]
    pub fn exported(&self, label: &[u8]) -> [u8; 32] {
        let key = ring::hmac::Key::new(ring::hmac::HMAC_SHA256, &self.bytes);
        let mut out = [0_u8; 32];
        out.copy_from_slice(ring::hmac::sign(&key, label).as_ref());
        out
    }

    /// `plain` sealed for the other side : a new random nonce, the ciphertext, its tag.
    ///
    /// # Errors
    ///
    /// When no random bytes can be read.
    pub fn seal(&self, aad: &[u8], plain: &[u8]) -> Result<Vec<u8>, ChannelError> {
        let mut nonce = [0_u8; NONCE_LEN];
        rand::SystemRandom::new().fill(&mut nonce).map_err(|_| ChannelError::Random)?;
        self.seal_with(nonce, aad, plain)
    }

    /// [`Self::seal`] with a given nonce, which must never be used twice with the same key.
    fn seal_with(&self, nonce: [u8; NONCE_LEN], aad: &[u8], plain: &[u8]) -> Result<Vec<u8>, ChannelError> {
        let mut sealed = Vec::with_capacity(NONCE_LEN + plain.len() + TAG_LEN);
        sealed.extend_from_slice(&nonce);
        sealed.extend_from_slice(plain);
        let tag = self
            .key
            .seal_in_place_separate_tag(
                aead::Nonce::assume_unique_for_key(nonce),
                aead::Aad::from(aad),
                &mut sealed[NONCE_LEN..],
            )
            .map_err(|_| ChannelError::Unreadable)?;
        sealed.extend_from_slice(tag.as_ref());
        Ok(sealed)
    }

    /// What a message of the other side holds, opened in its own buffer.
    ///
    /// # Errors
    ///
    /// When the message was not sealed with this key and this additional data, or was changed.
    pub fn open(&self, aad: &[u8], mut sealed: Vec<u8>) -> Result<Opened, ChannelError> {
        if sealed.len() < NONCE_LEN + TAG_LEN {
            return Err(ChannelError::Unreadable);
        }
        let mut nonce = [0_u8; NONCE_LEN];
        nonce.copy_from_slice(&sealed[..NONCE_LEN]);
        let length = self
            .key
            .open_within(aead::Nonce::assume_unique_for_key(nonce), aead::Aad::from(aad), &mut sealed, NONCE_LEN..)
            .map_err(|_| ChannelError::Unreadable)?
            .len();
        sealed.truncate(length);
        Ok(Opened { nonce, plain: sealed })
    }
}

/// The side of the server of a handshake : its public key, for the browser, and the key of the session.
#[derive(Debug)]
pub struct Agreed {
    /// The public key of the server, uncompressed.
    pub public_key: Vec<u8>,
    /// The key of the session.
    pub key: SessionKey,
}

/// Answers the public key of a browser : a key pair of the server for this session only, the shared secret of
/// both, and the key of the session derived from it.
///
/// # Errors
///
/// When the key of the browser is no uncompressed point of P-256, or no random bytes can be read.
pub fn agree(browser_public_key: &[u8]) -> Result<Agreed, ChannelError> {
    if browser_public_key.len() != PUBLIC_KEY_LEN || browser_public_key[0] != 0x04 {
        return Err(ChannelError::PublicKey);
    }
    let random = rand::SystemRandom::new();
    let private =
        agreement::EphemeralPrivateKey::generate(&agreement::ECDH_P256, &random).map_err(|_| ChannelError::Random)?;
    let public_key = private.compute_public_key().map_err(|_| ChannelError::Random)?.as_ref().to_vec();
    let peer = agreement::UnparsedPublicKey::new(&agreement::ECDH_P256, browser_public_key);
    let mut salt = Vec::with_capacity(2 * PUBLIC_KEY_LEN);
    salt.extend_from_slice(browser_public_key);
    salt.extend_from_slice(&public_key);
    let bytes = agreement::agree_ephemeral(private, &peer, |shared| derive(shared, &salt, SESSION_INFO))
        .map_err(|_| ChannelError::PublicKey)??;
    Ok(Agreed { public_key, key: SessionKey::from_bytes(bytes)? })
}

/// HKDF-SHA256 : 32 bytes of `secret`, with `salt` and `info`.
fn derive(secret: &[u8], salt: &[u8], info: &[u8]) -> Result<[u8; KEY_LEN], ChannelError> {
    let pseudo_random = hkdf::Salt::new(hkdf::HKDF_SHA256, salt).extract(secret);
    let info = [info];
    let mut out = [0_u8; KEY_LEN];
    pseudo_random
        .expand(&info, hkdf::HKDF_SHA256)
        .and_then(|material| material.fill(&mut out))
        .map_err(|_| ChannelError::Random)?;
    Ok(out)
}

/// The tickets of the sessions : the key of a session and the second it ends at, sealed with a key every process
/// of the installation derives from the same secret.
pub struct Tickets {
    key: SessionKey,
}

impl std::fmt::Debug for Tickets {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Tickets(..)")
    }
}

impl Tickets {
    /// The tickets sealed with a key derived from `secret`.
    ///
    /// # Errors
    ///
    /// Never in practice : the errors of the library.
    pub fn new(secret: &[u8]) -> Result<Self, ChannelError> {
        Ok(Self { key: SessionKey::from_bytes(derive(secret, TICKET_SALT, TICKET_INFO)?)? })
    }

    /// The ticket of a session which ends at `ends_at` (seconds since 1970).
    ///
    /// # Errors
    ///
    /// When no random bytes can be read.
    pub fn issue(&self, session: &SessionKey, ends_at: u64) -> Result<String, ChannelError> {
        let mut held = Vec::with_capacity(TICKET_LEN);
        held.push(TICKET_VERSION);
        held.extend_from_slice(&ends_at.to_be_bytes());
        held.extend_from_slice(&session.bytes);
        Ok(encode(&self.key.seal(TICKET_AAD, &held)?))
    }

    /// The key of the session of a ticket, at `now` (seconds since 1970).
    ///
    /// # Errors
    ///
    /// [`ChannelError::Ticket`] for a ticket this installation did not make, [`ChannelError::Expired`] for one whose
    /// session is over.
    pub fn open(&self, ticket: &str, now: u64) -> Result<SessionKey, ChannelError> {
        let sealed = decode(ticket).map_err(|_| ChannelError::Ticket)?;
        let held = self.key.open(TICKET_AAD, sealed).map_err(|_| ChannelError::Ticket)?.plain;
        if held.len() != TICKET_LEN || held[0] != TICKET_VERSION {
            return Err(ChannelError::Ticket);
        }
        let mut ends_at = [0_u8; 8];
        ends_at.copy_from_slice(&held[1..9]);
        if now >= u64::from_be_bytes(ends_at) {
            return Err(ChannelError::Expired);
        }
        let mut key = [0_u8; KEY_LEN];
        key.copy_from_slice(&held[9..]);
        SessionKey::from_bytes(key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn browser() -> (agreement::EphemeralPrivateKey, Vec<u8>) {
        let private =
            agreement::EphemeralPrivateKey::generate(&agreement::ECDH_P256, &rand::SystemRandom::new()).expect("a key");
        let public = private.compute_public_key().expect("its public key").as_ref().to_vec();
        (private, public)
    }

    #[test]
    fn bytes_are_written_as_base64_of_urls_without_padding_and_read_with_it_or_without() {
        // The letters of URLs (`-` and `_`), and nothing to fill the last group.
        assert_eq!(encode(&[0xfb, 0xff]), "-_8");
        assert_eq!(encode(&[0xfb, 0xff, 0xfe]), "-__-");
        assert_eq!(encode(b"a"), "YQ");
        assert_eq!(encode(&[]), "");
        // Read back : as written, with the padding a browser may add (all of it or less), and with blanks around it.
        for text in ["YQ", "YQ==", "YQ=", " YQ\n", "\tYQ== "] {
            assert_eq!(decode(text).ok().as_deref(), Some(&b"a"[..]), "{text:?}");
        }
        assert_eq!(decode("-_8").ok(), Some(vec![0xfb, 0xff]));
        assert_eq!(decode("-_8=").ok(), Some(vec![0xfb, 0xff]));
        assert_eq!(decode("").ok(), Some(Vec::new()));
        // What is no Base64 of URLs is refused : the letters of the other alphabet, a blank inside, bits which are
        // left over, a length no bytes have, more padding than there can be, padding in front.
        for text in ["+/8", "Y Q", "YR", "Y", "YQ===", "=YQ"] {
            assert_eq!(decode(text), Err(ChannelError::Unreadable), "{text:?}");
        }
        for bytes in [&b""[..], b"a", b"ab", b"abc", &[0, 255, 128, 7], &[0x07; 32]] {
            assert_eq!(decode(&encode(bytes)).ok().as_deref(), Some(bytes));
        }
    }

    #[test]
    fn both_sides_derive_the_same_key() {
        let (private, public) = browser();
        let agreed = agree(&public).expect("agreed");
        assert_eq!(agreed.public_key.len(), PUBLIC_KEY_LEN);
        let mut salt = public;
        salt.extend_from_slice(&agreed.public_key);
        let peer = agreement::UnparsedPublicKey::new(&agreement::ECDH_P256, agreed.public_key.clone());
        let bytes = agreement::agree_ephemeral(private, &peer, |shared| derive(shared, &salt, SESSION_INFO))
            .expect("agreed")
            .expect("derived");
        assert_eq!(bytes, agreed.key.bytes);
    }

    #[test]
    fn a_session_has_a_name_which_says_nothing_of_its_key() {
        let key = SessionKey::from_bytes([7; KEY_LEN]).expect("a key");
        let same = SessionKey::from_bytes([7; KEY_LEN]).expect("a key");
        let mut bytes = [7; KEY_LEN];
        bytes[KEY_LEN - 1] = 8;
        let other = SessionKey::from_bytes(bytes).expect("a key");
        assert_eq!(key.id(), same.id());
        assert_ne!(key.id(), other.id());
        assert_eq!(key.id().len(), SESSION_ID_LEN);
        // The first bytes of SHA-256 of the label and the key : none of the key itself.
        // `sha256("am-sc1 session id" + key)`, as Node.js computes it : the same on every process.
        assert_eq!(encode(&key.id()), "3elEbmhuCuG9YhGmSrpnGw");
        assert!(!key.bytes.windows(4).any(|part| key.id().windows(4).any(|named| named == part)));
        // Two sessions of two handshakes have two names.
        let (_, public) = browser();
        let (first, second) = (agree(&public).expect("agreed"), agree(&public).expect("agreed"));
        assert_ne!(first.key.id(), second.key.id());
    }

    #[test]
    fn keys_which_are_no_points_are_refused() {
        assert_eq!(agree(&[4; 10]).map(|_| ()), Err(ChannelError::PublicKey));
        assert_eq!(agree(&[4; PUBLIC_KEY_LEN]).map(|_| ()), Err(ChannelError::PublicKey));
        let (_, mut public) = browser();
        public[0] = 0x02;
        assert_eq!(agree(&public).map(|_| ()), Err(ChannelError::PublicKey));
    }

    #[test]
    fn a_message_opens_with_its_key_and_its_additional_data_only() {
        let key = SessionKey::from_bytes([7; KEY_LEN]).expect("a key");
        let sealed = key.seal(b"one", b"hello").expect("sealed");
        assert_eq!(sealed.len(), NONCE_LEN + 5 + TAG_LEN);
        let opened = key.open(b"one", sealed.clone()).expect("opened");
        assert_eq!(opened.plain, b"hello");
        assert_eq!(opened.nonce, sealed[..NONCE_LEN]);
        assert_eq!(key.open(b"two", sealed.clone()).map(|_| ()), Err(ChannelError::Unreadable));
        let mut changed = sealed.clone();
        changed[NONCE_LEN] ^= 1;
        assert_eq!(key.open(b"one", changed).map(|_| ()), Err(ChannelError::Unreadable));
        let other = SessionKey::from_bytes([8; KEY_LEN]).expect("a key");
        assert_eq!(other.open(b"one", sealed).map(|_| ()), Err(ChannelError::Unreadable));
        assert_eq!(key.open(b"one", vec![0; NONCE_LEN + TAG_LEN - 1]).map(|_| ()), Err(ChannelError::Unreadable));
        let empty = key.seal(b"one", b"").expect("sealed");
        assert!(key.open(b"one", empty).expect("opened").plain.is_empty());
    }

    /// What Web Crypto gives for the same inputs (`crypto.subtle` of Node.js 22, the API of the browsers) : the key
    /// of HKDF-SHA256 and a message of AES-GCM, so that the browser and the server read each other.
    #[test]
    fn web_crypto_reads_the_same() {
        let secret: Vec<u8> = (0..32).collect();
        let salt: Vec<u8> = (0..130).map(|byte: u32| u8::try_from(byte % 256).expect("a byte")).collect();
        let bytes = derive(&secret, &salt, SESSION_INFO).expect("derived");
        assert_eq!(encode(&bytes), "C646usQQPLDiPUGxxTs-82K9nK0-195OgqvryU6DJDI");
        let key = SessionKey::from_bytes(bytes).expect("a key");
        let sealed = key.seal_with([9; NONCE_LEN], b"am-sc1 request", b"{\"m\":\"GET\"}").expect("sealed");
        assert_eq!(encode(&sealed), "CQkJCQkJCQkJCQkJ3ze4tWQqJF-hCRnQXU-kVP1ubgi9_crR9M0Q");
    }

    /// What `crypto.createHmac('sha256', key).update(label)` of Node.js gives : the local client computes the same.
    #[test]
    fn a_value_of_the_session_is_the_hmac_of_its_label() {
        let key = SessionKey::from_bytes([3; KEY_LEN]).expect("a key");
        assert_eq!(encode(&key.exported(b"am-lc1 exporter")), "qvo-5w127IzFW0c6IjlZ0B2snEJilC3NlXNbErfAjio");
        assert_ne!(key.exported(b"am-lc1 exporter"), key.exported(b"another label"));
        let other = SessionKey::from_bytes([4; KEY_LEN]).expect("a key");
        assert_ne!(key.exported(b"am-lc1 exporter"), other.exported(b"am-lc1 exporter"));
    }

    #[test]
    fn tickets_carry_the_key_until_the_end_of_the_session() {
        let tickets = Tickets::new(b"the secret of the installation").expect("tickets");
        let key = SessionKey::from_bytes([3; KEY_LEN]).expect("a key");
        let ticket = tickets.issue(&key, 1_000).expect("issued");
        assert_eq!(tickets.open(&ticket, 999).expect("opened").bytes, key.bytes);
        assert_eq!(tickets.open(&ticket, 1_000).map(|_| ()), Err(ChannelError::Expired));
        let other = Tickets::new(b"another installation").expect("tickets");
        assert_eq!(other.open(&ticket, 999).map(|_| ()), Err(ChannelError::Ticket));
        assert_eq!(tickets.open("not a ticket", 999).map(|_| ()), Err(ChannelError::Ticket));
        assert_eq!(tickets.open("", 999).map(|_| ()), Err(ChannelError::Ticket));
    }
}
