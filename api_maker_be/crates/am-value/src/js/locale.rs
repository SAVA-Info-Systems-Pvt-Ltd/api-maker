//! `String.prototype.localeCompare` of V8 without a locale (the root collation of ICU), for the texts API Maker
//! sorts that way : names of files and of items.
//!
//! The comparison goes by levels : first what the characters are (spaces and punctuation, then digits, then
//! letters, a letter with an accent as the letter, with `numeric` a run of digits as its number), then the
//! accents, then the case (a small letter before a capital), each from the left. Characters which are none of
//! these come after the letters, by their code points.

use std::cmp::Ordering;

/// The punctuation and the symbols of ASCII in the order of the root collation, a space first.
const PUNCTUATION: &str = " _-,;:!?.'\"()[]{}@*/\\&#%`^+<=>|~$";

/// What a character is at the first level.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Primary {
    Punctuation(usize),
    /// A digit, or with `numeric` a run of digits : their value as digits without leading zeros.
    Number(String),
    Letter(char),
    Other(u32),
}

/// A character of the root collation : its first level, its accent and its case.
fn weights(c: char) -> (Primary, u8, u8) {
    if let Some(at) = PUNCTUATION.find(c) {
        return (Primary::Punctuation(at), 0, 0);
    }
    if c.is_ascii_digit() {
        return (Primary::Number(c.to_string()), 0, 0);
    }
    if c.is_ascii_alphabetic() {
        return (Primary::Letter(c.to_ascii_lowercase()), 0, u8::from(c.is_ascii_uppercase()));
    }
    if let Some((base, accent)) = base_of(c) {
        return (Primary::Letter(base.to_ascii_lowercase()), accent, u8::from(base.is_ascii_uppercase()));
    }
    (Primary::Other(u32::from(c)), 0, 0)
}

/// The letter of Latin-1 with an accent, and which accent.
fn base_of(c: char) -> Option<(char, u8)> {
    let (base, accent) = match c {
        'à' => ('a', 1),
        'á' => ('a', 2),
        'â' => ('a', 3),
        'ã' => ('a', 4),
        'ä' => ('a', 5),
        'å' => ('a', 6),
        'ç' => ('c', 1),
        'è' => ('e', 1),
        'é' => ('e', 2),
        'ê' => ('e', 3),
        'ë' => ('e', 4),
        'ì' => ('i', 1),
        'í' => ('i', 2),
        'î' => ('i', 3),
        'ï' => ('i', 4),
        'ñ' => ('n', 1),
        'ò' => ('o', 1),
        'ó' => ('o', 2),
        'ô' => ('o', 3),
        'õ' => ('o', 4),
        'ö' => ('o', 5),
        'ù' => ('u', 1),
        'ú' => ('u', 2),
        'û' => ('u', 3),
        'ü' => ('u', 4),
        'ý' | 'ÿ' => ('y', 1),
        'À' => ('A', 1),
        'Á' => ('A', 2),
        'Â' => ('A', 3),
        'Ã' => ('A', 4),
        'Ä' => ('A', 5),
        'Å' => ('A', 6),
        'Ç' => ('C', 1),
        'È' => ('E', 1),
        'É' => ('E', 2),
        'Ê' => ('E', 3),
        'Ë' => ('E', 4),
        'Ì' => ('I', 1),
        'Í' => ('I', 2),
        'Î' => ('I', 3),
        'Ï' => ('I', 4),
        'Ñ' => ('N', 1),
        'Ò' => ('O', 1),
        'Ó' => ('O', 2),
        'Ô' => ('O', 3),
        'Õ' => ('O', 4),
        'Ö' => ('O', 5),
        'Ù' => ('U', 1),
        'Ú' => ('U', 2),
        'Û' => ('U', 3),
        'Ü' => ('U', 4),
        'Ý' => ('Y', 1),
        _ => return None,
    };
    Some((base, accent))
}

/// The keys of a text at each level.
fn keys(text: &str, numeric: bool) -> (Vec<Primary>, Vec<u8>, Vec<u8>) {
    let mut primary = Vec::new();
    let mut accents = Vec::new();
    let mut cases = Vec::new();
    let chars: Vec<char> = text.chars().collect();
    let mut at = 0;
    while at < chars.len() {
        if numeric && chars[at].is_ascii_digit() {
            let start = at;
            while at < chars.len() && chars[at].is_ascii_digit() {
                at += 1;
            }
            let digits: String = chars[start..at].iter().collect();
            let trimmed = digits.trim_start_matches('0');
            primary.push(Primary::Number(if trimmed.is_empty() { "0".to_owned() } else { trimmed.to_owned() }));
            accents.push(0);
            cases.push(0);
            continue;
        }
        let (first, accent, case) = weights(chars[at]);
        primary.push(first);
        accents.push(accent);
        cases.push(case);
        at += 1;
    }
    (primary, accents, cases)
}

fn compare_primary(left: &Primary, right: &Primary) -> Ordering {
    match (left, right) {
        // A number : the one with more digits is the bigger, then digit by digit.
        (Primary::Number(left), Primary::Number(right)) => left.len().cmp(&right.len()).then_with(|| left.cmp(right)),
        _ => left.cmp(right),
    }
}

/// `left.localeCompare(right, undefined, { numeric })`, as an order.
#[must_use]
pub fn compare(left: &str, right: &str, numeric: bool) -> Ordering {
    let (left_primary, left_accents, left_cases) = keys(left, numeric);
    let (right_primary, right_accents, right_cases) = keys(right, numeric);
    for (a, b) in left_primary.iter().zip(&right_primary) {
        let order = compare_primary(a, b);
        if order != Ordering::Equal {
            return order;
        }
    }
    left_primary
        .len()
        .cmp(&right_primary.len())
        .then_with(|| left_accents.cmp(&right_accents))
        .then_with(|| left_cases.cmp(&right_cases))
        .then_with(|| left.cmp(right))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_sorted_as_v8_sorts_them() {
        // `names.sort((a, b) => b.localeCompare(a, undefined, { numeric: true }))` in Node.js 22.
        let expected = [
            "x.yaml",
            "X.ts",
            "x.ts",
            "x.docs.json",
            "x.config.ts",
            "versions/10/x.ts",
            "versions/2/x.ts",
            "versions/1.0.0/x.ts",
            "report.md",
            "README.md",
            "Readme.md",
            "readme.md",
            "pre-hooks/h.ts",
            "post-hooks/a.ts",
            "pnpm-workspace.yaml",
            "f.ts",
            "é.ts",
            "e.ts",
            "Dockerfile.base",
            "Dockerfile",
            "data.yaml",
            "b.ts",
            "actions.yaml",
            "a10.ts",
            "a2.ts",
            "a1.ts",
            "a$b.ts",
            "a~b.ts",
            "a|b.ts",
            "a>b.ts",
            "a=b.ts",
            "a<b.ts",
            "a+b.ts",
            "a^b.ts",
            "a`b.ts",
            "a%b.ts",
            "a#b.ts",
            "a&b.ts",
            "a/b.ts",
            "a*b.ts",
            "a@b.ts",
            "a{b}.ts",
            "a[b].ts",
            "a(1).ts",
            "a'b.ts",
            "A.ts",
            "a.b.ts",
            "a?b.ts",
            "a!b.ts",
            "a:b.ts",
            "a;b.ts",
            "a,b.ts",
            "a-b.ts",
            "a_b.ts",
            "a b.ts",
            "1.ts",
            ".gitignore",
            "_x.ts",
        ];
        let mut names: Vec<&str> = expected.to_vec();
        names.reverse();
        names.sort_by(|a, b| compare(b, a, true));
        assert_eq!(names, expected);
    }
}
