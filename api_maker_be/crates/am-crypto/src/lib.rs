//! Encryption, hashing and tokens of API Maker.
//!
//! Everything here reads what the Node.js backend wrote and writes what it can read : encrypted fields stored in
//! databases, payloads exchanged with frontends, and the tokens clients hold. The formats are therefore the ones
//! of the libraries that backend used, reproduced exactly :
//!
//! - [`passphrase`] : `CryptoJS.AES / RC4 / TripleDES` with a passphrase (the OpenSSL `Salted__` format),
//! - [`fixed_iv`] : AES-256-CBC with a fixed IV, for values which must encrypt to the same text every time,
//! - [`hash`] : HMAC-SHA256,
//! - [`jwt`] : JSON Web Tokens as the `jsonwebtoken` package signs and verifies them,
//! - [`jws`] : tokens as Supabase signs and checks them (HS256 with a project's JWT secret, ES256 with its signing key),
//! - [`env`] : values of the settings kept encrypted with RSA (`EncDecEnvUtils`),
//! - [`saml_key`] : what SAML reads and signs with a key of RSA.
//!
//! None of those encryption formats authenticates its ciphertext. They exist for compatibility with stored data.
//! [`v2`] is what takes their place where nothing but this backend reads a value : the same secrets of the
//! settings, a key derived from them, AES-256-GCM. A value says which format it is by its beginning, both are read
//! everywhere, and the second one is written where the settings say so.
//!
//! [`channel`] is this backend's own : the encrypted channel of the admin panel (ECDH on P-256, HKDF-SHA256,
//! AES-256-GCM), which authenticates every message. So is [`sealed`] : data sealed with a password a person chose
//! (PBKDF2-HMAC-SHA256, AES-256-GCM), the secrets of a file of exported settings.

pub mod channel;
mod dust;
pub mod env;
pub mod fixed_iv;
pub mod hash;
pub mod jws;
pub mod jwt;
pub mod passphrase;
pub mod saml_key;
pub mod sealed;
pub mod v2;
