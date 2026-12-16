//! Base64 text the way Node.js reads it (`Buffer.from(text, 'base64')`).
//!
//! Node.js reads any text : a letter which is no base64 is skipped, a `=` ends the text, the letters of both
//! alphabets are taken (`+` and `/`, `-` and `_`), and what is left of an incomplete group of four still gives
//! the bytes it holds. A letter outside Latin-1 counts as its low byte, as Node.js looks at the UTF-16 units
//! of the text one byte at a time : `Ł` (U+0141) is read as `A`.

/// The six bits a letter of base64 stands for.
const fn bits_of(letter: u8) -> Option<u32> {
    Some(match letter {
        b'A'..=b'Z' => (letter - b'A') as u32,
        b'a'..=b'z' => (letter - b'a') as u32 + 26,
        b'0'..=b'9' => (letter - b'0') as u32 + 52,
        b'+' | b'-' => 62,
        b'/' | b'_' => 63,
        _ => return None,
    })
}

/// `buffer.toString('base64')` : the standard alphabet, with `=` to fill the last group.
#[must_use]
pub fn encode(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for group in bytes.chunks(3) {
        let joined =
            group.iter().fold(0_u32, |joined, byte| (joined << 8) | u32::from(*byte)) << (8 * (3 - group.len()));
        for at in 0..4 {
            if at <= group.len() {
                out.push(char::from(LETTERS[((joined >> (18 - 6 * at)) & 63) as usize]));
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// The bytes Node.js reads a text as with `Buffer.from(text, 'base64')`.
#[must_use]
pub fn decode_like_node(text: &str) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(text.len() / 4 * 3 + 2);
    let mut group: u32 = 0;
    let mut letters = 0;
    for unit in text.encode_utf16() {
        // The low byte of the unit is what Node.js looks at.
        let letter = unit.to_le_bytes()[0];
        if letter == b'=' {
            break;
        }
        let Some(bits) = bits_of(letter) else { continue };
        group = (group << 6) | bits;
        letters += 1;
        // Two letters hold one byte, three hold two, four hold three.
        #[expect(
            clippy::cast_possible_truncation,
            reason = "the low byte of the group is the byte the letter completes"
        )]
        match letters {
            2 => bytes.push((group >> 4) as u8),
            3 => bytes.push((group >> 2) as u8),
            4 => {
                bytes.push(group as u8);
                group = 0;
                letters = 0;
            }
            _ => {}
        }
    }
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_like_node() {
        assert_eq!(encode(b""), "");
        assert_eq!(encode(b"h"), "aA==");
        assert_eq!(encode(b"he"), "aGU=");
        assert_eq!(encode(b"hello"), "aGVsbG8=");
        assert_eq!(decode_like_node(&encode(&[0, 255, 7, 128])), vec![0, 255, 7, 128]);
    }

    #[test]
    fn base64_is_read_like_node_reads_it() {
        assert_eq!(decode_like_node("aGVsbG8="), b"hello");
        assert_eq!(decode_like_node("aGVsbG8"), b"hello");
        assert_eq!(decode_like_node("aGVsbG8=ignored"), b"hello");
        assert_eq!(decode_like_node(" a G\nVs "), b"hel");
        assert_eq!(decode_like_node("a"), b"");
        assert_eq!(decode_like_node(""), b"");
        // Both alphabets.
        assert_eq!(decode_like_node("-_-_"), decode_like_node("+/+/"));
        // A letter outside Latin-1 is its low byte : U+0141 is `A`, U+013D is `=`.
        assert_eq!(decode_like_node("\u{141}\u{142}\u{143}\u{144}"), [0x00, 0x10, 0x83]);
        assert_eq!(decode_like_node("aGVs\u{13d}bG8"), b"hel");
    }

    /// The same bytes as Node.js gives (`tests/data/base64_vectors.json`, recorded from `Buffer.from(text, 'base64')`).
    #[test]
    fn texts_are_read_as_the_bytes_node_reads_them_as() {
        let vectors: Vec<(String, String)> =
            serde_json::from_str(include_str!("../tests/data/base64_vectors.json")).unwrap_or_default();
        assert!(vectors.len() >= 460, "the vectors file lost entries");
        for (text, expected) in &vectors {
            let bytes = decode_like_node(text);
            let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
            assert_eq!(hex, *expected, "{text:?}");
        }
    }
}
