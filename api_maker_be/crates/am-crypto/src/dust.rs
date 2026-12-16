//! The letter substitution applied on top of fixed-IV ciphertexts.
//!
//! A Vigenère substitution over a fixed alphabet with a fixed keyword : it only changes how the hex text of a
//! ciphertext looks. Stored values carry it, so it is applied and removed here exactly as the Node.js backend does.
//! Characters outside the alphabet pass through unchanged and do not advance the keyword.

const ALPHABET: &[u8; 91] =
    br#"rasctquvdwbjxlkeymhnziogpfEAFBGMQNPOCRHJSLKTIZUYVXWD!@#$%^&*()_+=-|]}[{'";:/?.>,<1325849760"#;
const KEYWORD: &[u8; 31] = b"cDtcvhPKeWVKZ4ZN45AiNhM45Ppyrzb";

/// Position of every ASCII character in the alphabet, `u8::MAX` for the ones which are not in it.
const POSITIONS: [u8; 128] = positions();

const fn positions() -> [u8; 128] {
    let mut table = [u8::MAX; 128];
    let mut index = 0;
    while index < ALPHABET.len() {
        #[expect(clippy::cast_possible_truncation, reason = "the alphabet has 91 characters")]
        {
            table[ALPHABET[index] as usize] = index as u8;
        }
        index += 1;
    }
    table
}

fn position(character: u8) -> Option<usize> {
    POSITIONS.get(usize::from(character)).copied().filter(|position| *position != u8::MAX).map(usize::from)
}

/// Applies the substitution.
pub(crate) fn add(text: &str) -> String {
    substitute(text, |character, key| (character + key) % ALPHABET.len())
}

/// Removes the substitution.
pub(crate) fn remove(text: &str) -> String {
    substitute(text, |character, key| (character + ALPHABET.len() - key) % ALPHABET.len())
}

fn substitute(text: &str, shift: impl Fn(usize, usize) -> usize) -> String {
    let mut output = String::with_capacity(text.len());
    let mut key_index = 0;
    for character in text.chars() {
        let in_alphabet = u8::try_from(character).ok().and_then(position);
        let Some(character_position) = in_alphabet else {
            output.push(character);
            continue;
        };
        // Every keyword character is in the alphabet, see the tests.
        let key_position = position(KEYWORD[key_index]).unwrap_or(0);
        output.push(char::from(ALPHABET[shift(character_position, key_position)]));
        key_index = (key_index + 1) % KEYWORD.len();
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The calls of the unit tests of the Node.js backend to `InsertDustInString.removeDust`, as they were recorded
    /// (kept with the other recorded calls, in am-core).
    #[test]
    fn remove_dust_replays_the_unit_tests_of_node() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../am-core/tests/data/jest/InsertDustInString.jsonl");
        let text = std::fs::read_to_string(path).unwrap_or_default();
        let mut compared = 0;
        for line in text.lines().filter(|line| !line.is_empty()) {
            let call: serde_json::Value = serde_json::from_str(line).unwrap_or_default();
            if call["f"] != "removeDust" {
                continue;
            }
            let given = call["a"][0].as_str().unwrap_or_default();
            assert_eq!(remove(given), call["r"].as_str().unwrap_or_default(), "{line}");
            compared += 1;
        }
        assert!(compared > 0, "no call of removeDust in {path}");
    }

    #[test]
    fn the_alphabet_has_no_duplicates_and_holds_the_keyword() {
        for (index, character) in ALPHABET.iter().enumerate() {
            assert_eq!(position(*character), Some(index), "{:?}", char::from(*character));
        }
        for character in KEYWORD {
            assert!(position(*character).is_some(), "{:?}", char::from(*character));
        }
    }

    /// Outputs of `InsertDustInString.addDust` of the Node.js backend.
    #[test]
    fn matches_node() {
        assert_eq!(add("c62d6ed276977cf17d66aa5036dc6e14"), "uX9jqNKPxVIJK6{g2afnPnp8/QQn6Or6");
        assert_eq!(add("Hello, World! 123 ~ é"), "L|myBu 5=e+%c O>C ~ é");
    }

    #[test]
    fn remove_is_the_inverse_of_add() {
        for text in ["", "c62d6ed276977cf17d66aa5036dc6e14", "Hello, World! 123 ~ é", "ગુજરાતી ✓ <tag> \"quoted\" 'x'"]
        {
            assert_eq!(remove(&add(text)), text);
        }
        assert_eq!(remove("uX9jqNKPxVIJK6{g2afnPnp8/QQn6Or6"), "c62d6ed276977cf17d66aa5036dc6e14");
    }

    #[test]
    fn the_keyword_wraps_around() {
        let text = "0".repeat(KEYWORD.len() * 2 + 3);
        let dusted = add(&text);
        assert_eq!(dusted[..KEYWORD.len()], dusted[KEYWORD.len()..KEYWORD.len() * 2]);
        assert_eq!(remove(&dusted), text);
    }
}
