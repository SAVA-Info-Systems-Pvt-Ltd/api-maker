//! Inputs nobody wrote on purpose : texts and bytes made by chance, and good ones broken by chance.
//!
//! What reads the words of a caller (a body, a query string, a token, a date, a file of a repository) must answer
//! every one of them, never panic : a panic in a request is a 500 at best, and in a task of the process the end of
//! that task. The tests of the crates give their readers thousands of such inputs ([`never_panics`]).
//!
//! The chance is counted from a seed, so a run is the same every time : a test which fails names its input, and
//! fails again until what it found is mended.
//!
//! One file for every crate : `#[path = "../../am-value/tests/common/chance.rs"] mod chance;`.
#![allow(dead_code, unreachable_pub, reason = "each test takes what it needs of this file")]

use std::fmt::Debug;
use std::panic::{AssertUnwindSafe, catch_unwind};

/// Numbers by chance, the same ones for the same seed (xorshift64*).
pub struct Chance(u64);

impl Chance {
    pub fn new(seed: u64) -> Self {
        // No seed is zero : the numbers would all be zero.
        Self(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1)
    }

    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    /// A number below `limit` (0 for no limit at all).
    pub fn below(&mut self, limit: usize) -> usize {
        if limit == 0 { 0 } else { usize::try_from(self.next() % (limit as u64)).unwrap_or(0) }
    }

    /// Once in `times`.
    pub fn once_in(&mut self, times: usize) -> bool {
        self.below(times) == 0
    }

    pub fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len())]
    }

    /// Bytes of any kind, `most` of them at most.
    pub fn bytes(&mut self, most: usize) -> Vec<u8> {
        let length = self.below(most + 1);
        (0..length).map(|_| (self.next() & 0xff) as u8).collect()
    }

    /// A text of up to `most` pieces of `pieces`, with a letter of any language now and then.
    pub fn text(&mut self, pieces: &[&str], most: usize) -> String {
        let count = self.below(most + 1);
        let mut text = String::new();
        for _ in 0..count {
            if self.once_in(12) {
                text.push(*self.pick(&STRANGE));
            } else {
                text.push_str(self.pick(pieces));
            }
        }
        text
    }

    /// A good text, broken : a part cut out, doubled, put elsewhere or replaced, a few times. Letters stay whole.
    pub fn broken(&mut self, good: &str, pieces: &[&str]) -> String {
        let mut letters: Vec<char> = good.chars().collect();
        for _ in 0..=self.below(3) {
            let at = self.below(letters.len() + 1);
            let length = self.below(8).min(letters.len() - at);
            match self.below(6) {
                0 => drop(letters.drain(at..at + length)),
                1 => {
                    let part: Vec<char> = letters[at..at + length].to_vec();
                    letters.splice(at..at, part);
                }
                2 => {
                    let piece: Vec<char> = self.pick(pieces).chars().collect();
                    letters.splice(at..at, piece);
                }
                3 => {
                    let piece: Vec<char> = self.pick(pieces).chars().collect();
                    letters.splice(at..at + length, piece);
                }
                4 => letters.truncate(at),
                _ => letters.insert(at, *self.pick(&STRANGE)),
            }
        }
        letters.into_iter().collect()
    }
}

/// Letters which are more than one byte, or mean something to what reads a text.
pub const STRANGE: [char; 16] = [
    'é',
    'ß',
    '中',
    '😀',
    '\u{0}',
    '\u{7f}',
    '\u{feff}',
    '\u{2028}',
    '\u{202e}',
    '\u{301}',
    '\u{d7ff}',
    '\u{e000}',
    '\u{10ffff}',
    '\t',
    '\r',
    '\n',
];

/// Gives `check` the `count` inputs `make` makes from `seed` on. An input which makes it panic fails the test, named
/// with the number it was made under.
///
/// # Panics
///
/// When `check` panics for an input.
pub fn never_panics<I: Debug>(
    what: &str,
    seed: u64,
    count: usize,
    mut make: impl FnMut(&mut Chance) -> I,
    check: impl Fn(&I),
) {
    let mut failed = Vec::new();
    for number in 0..count {
        let mut chance = Chance::new(seed.wrapping_add(number as u64));
        let input = make(&mut chance);
        if catch_unwind(AssertUnwindSafe(|| check(&input))).is_err() {
            failed.push(format!("#{number} : {input:?}"));
            if failed.len() >= 5 {
                break;
            }
        }
    }
    assert!(
        failed.is_empty(),
        "{what} panicked for {} of {count} inputs, the first ones :\n{}",
        failed.len(),
        failed.join("\n")
    );
}
