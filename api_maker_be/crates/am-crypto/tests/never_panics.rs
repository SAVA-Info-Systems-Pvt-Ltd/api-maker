//! What reads a token or a ciphertext a caller sent answers every one of them : texts made by chance, and good
//! ones broken by chance, are refused, never a panic.

#[path = "../../am-value/tests/common/chance.rs"]
mod chance;

use am_crypto::jwt::{self, Algorithm, RsaKey, SignOptions, VerifyOptions};
use am_crypto::passphrase::{self, Cipher};
use am_crypto::{channel, env, fixed_iv, hash};
use chance::never_panics;

/// What tokens and ciphertexts are written with : the letters of Base64 of both kinds, and what breaks them.
const PIECES: [&str; 34] = [
    ".",
    "..",
    "-",
    "_",
    "+",
    "/",
    "=",
    "==",
    "A",
    "QQ",
    "e30",
    "eyJhbGciOiJIUzI1NiJ9",
    "eyJhbGciOiJub25lIn0",
    "eyJhbGciOiJSUzI1NiJ9",
    "eyJleHAiOjF9",
    "U2FsdGVkX18",
    "Salted__",
    " ",
    "\n",
    "é",
    "😀",
    "\u{0}",
    "%",
    ":",
    "{",
    "}",
    "\"",
    "null",
    "0",
    "9999999999999999999999",
    "AAAA",
    "////",
    "a",
    "Zm9v",
];

#[test]
fn any_token_is_verified_or_refused() {
    let mut payload = serde_json::Map::new();
    payload.insert("sub".to_owned(), serde_json::json!("a"));
    payload.insert("aud".to_owned(), serde_json::json!(["x", "y"]));
    let good: Vec<String> = Algorithm::ALL
        .into_iter()
        .map(|algorithm| {
            jwt::sign(
                &payload,
                b"secret",
                &SignOptions { algorithm, expires_in: Some(60.0), ..SignOptions::default() },
                1_700_000_000,
            )
            .expect("a token")
        })
        .collect();
    let options = [
        VerifyOptions::default(),
        VerifyOptions {
            algorithms: Some(vec![Algorithm::Hs512]),
            audience: Some(vec!["x".to_owned()]),
            issuer: Some(vec!["i".to_owned()]),
            max_age: Some(1),
            ..VerifyOptions::default()
        },
        VerifyOptions {
            ignore_expiration: true,
            ignore_not_before: true,
            clock_tolerance: i64::MAX,
            subject: Some("a".to_owned()),
            jwtid: Some(String::new()),
            ..VerifyOptions::default()
        },
        VerifyOptions { clock_tolerance: i64::MIN, max_age: Some(i64::MIN), ..VerifyOptions::default() },
    ];
    // A key of RSA as an issuer publishes one (a small one : nothing is signed with it here).
    let key = RsaKey::of_jwk("AQAB", "AQAB");
    never_panics(
        "the readers of a token",
        200,
        8000,
        |chance| {
            let token = if chance.once_in(2) {
                let good = chance.pick(&good).clone();
                chance.broken(&good, &PIECES)
            } else {
                chance.text(&PIECES, 12)
            };
            (
                token,
                chance.below(options.len()),
                *chance.pick(&[i64::MIN, -1, 0, 1_700_000_000, 1_700_000_030, 1_700_000_090, i64::MAX]),
            )
        },
        |(token, option, now)| {
            let _ = jwt::header_of(token);
            let _ = jwt::payload_of(token);
            for secret in [&b"secret"[..], b"", b"\x00\xff"] {
                let _ = jwt::verify(token, secret, &options[*option], *now);
            }
            if let Some(key) = &key {
                let _ = jwt::verify_rsa(token, key, &options[*option], *now);
            }
        },
    );
    never_panics(
        "the key an issuer publishes",
        201,
        2000,
        |chance| (chance.text(&PIECES, 8), chance.text(&PIECES, 4)),
        |(modulus, exponent)| {
            let _ = RsaKey::of_jwk(modulus, exponent);
        },
    );
    // A token which was signed is still verified.
    assert!(jwt::verify(&good[0], b"secret", &VerifyOptions::default(), 1_700_000_030).is_ok());
}

#[test]
fn any_ciphertext_is_decrypted_or_refused() {
    let ciphers = [Cipher::Aes, Cipher::Rc4, Cipher::TripleDes];
    let good: Vec<(Cipher, String)> = ciphers
        .into_iter()
        .map(|cipher| (cipher, passphrase::encrypt(cipher, "what was kept, é", "a passphrase").expect("encrypted")))
        .collect();
    never_panics(
        "passphrase::decrypt",
        202,
        8000,
        |chance| {
            let (cipher, text) = if chance.once_in(2) {
                let (cipher, good) = chance.pick(&good).clone();
                (cipher, chance.broken(&good, &PIECES))
            } else {
                (*chance.pick(&ciphers), chance.text(&PIECES, 16))
            };
            (cipher, text, (*chance.pick(&["a passphrase", "", "é", "\u{0}"])).to_owned())
        },
        |(cipher, text, passphrase)| {
            let _ = passphrase::decrypt(*cipher, text, passphrase);
        },
    );
    for (cipher, good) in &good {
        assert_eq!(passphrase::decrypt(*cipher, good, "a passphrase").as_deref(), Ok("what was kept, é"));
    }
    // The values of a file of settings, and what is kept with a key of its own.
    let key = "0123456789abcdef0123456789abcdef";
    let kept = fixed_iv::encrypt("a connection string", key).expect("encrypted");
    never_panics(
        "fixed_iv and env",
        203,
        6000,
        |chance| {
            let text = if chance.once_in(2) { chance.broken(&kept, &PIECES) } else { chance.text(&PIECES, 16) };
            (text, (*chance.pick(&[key, "", "short", "é".repeat(16).as_str(), "0123456789abcdef"])).to_owned())
        },
        |(text, key)| {
            let _ = fixed_iv::decrypt(text, key);
            let _ = fixed_iv::encrypt(text, key);
            let _ = env::decrypt(text);
            let _ = env::plain(text);
            let _ = env::encrypt(text.as_bytes());
        },
    );
    assert_eq!(fixed_iv::decrypt(&kept, key).as_deref(), Ok("a connection string"));
}

#[test]
fn anything_sent_on_the_channel_of_the_panel_is_opened_or_refused() {
    let session = channel::SessionKey::from_bytes([7; 32]).expect("a key");
    let sealed = session.seal(b"about", b"what the panel says").expect("sealed");
    let tickets = channel::Tickets::new(b"a secret of the server").expect("tickets");
    let ticket = tickets.issue(&session, 2_000_000_000).expect("a ticket");
    never_panics(
        "the channel of the panel",
        204,
        8000,
        |chance| {
            let mut bytes = if chance.once_in(2) { sealed.clone() } else { chance.bytes(80) };
            // Some bytes changed, some cut off, some added.
            for _ in 0..chance.below(4) {
                if !bytes.is_empty() {
                    let at = chance.below(bytes.len());
                    match chance.below(3) {
                        0 => bytes[at] ^= 1 << chance.below(8),
                        1 => bytes.truncate(at),
                        _ => bytes.extend_from_slice(&chance.bytes(8)),
                    }
                }
            }
            let text = if chance.once_in(2) { chance.broken(&ticket, &PIECES) } else { chance.text(&PIECES, 16) };
            (bytes, text, *chance.pick(&[0_u64, 1_999_999_999, 2_000_000_000, 2_000_000_001, u64::MAX]))
        },
        |(bytes, text, now)| {
            let _ = session.open(b"about", bytes.clone());
            let _ = session.open(b"", bytes.clone());
            let _ = channel::agree(bytes);
            let _ = channel::decode(text);
            let _ = tickets.open(text, *now);
            let _ = channel::encode(bytes);
            for algorithm in ["md5", "sha1", "sha256", "sha384", "sha512", "sha3-256", "", "é"] {
                let _ = hash::digest(algorithm, Some(bytes), bytes);
                let _ = hash::digest(algorithm, None, bytes);
            }
        },
    );
    // What was sealed is still opened, and what was issued is still taken.
    assert!(session.open(b"about", sealed).is_ok());
    assert!(tickets.open(&ticket, 1_999_999_999).is_ok());
}
