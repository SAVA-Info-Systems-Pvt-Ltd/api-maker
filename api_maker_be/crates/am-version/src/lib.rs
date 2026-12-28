//! The number of API Maker : the version of this workspace, and in a release the number of that release.
//!
//! What says the number asks [`version`], never `env!("CARGO_PKG_VERSION")` in its own crate : that writes the number
//! into the code of each function which says it. Here it is in no code at all : it stands in a place of its own among the
//! data of a program, behind a mark. The crates of a release are compiled with a placeholder for it (`0.0.0-release`),
//! and `scripts/release/number.pl` writes the number of the release into that place of each program once it is linked.
//! So a release of another number compiles nothing of what stands on this crate, which is the whole engine.

use std::hint::black_box;

/// What stands before the number in the bytes of a program (`scripts/release/number.pl` looks for it).
const MARK: &str = "AM-VERSION-NUMBER:";

/// The bytes a number has, the zeros behind it counted (`scripts/release/number.pl` writes as many).
const ROOM: usize = 64;

/// The place of the number : the mark, the number, zeros.
static PLACE: [u8; MARK.len() + ROOM] = place_of(env!("CARGO_PKG_VERSION"));

/// The bytes of the place of a number.
const fn place_of(number: &str) -> [u8; MARK.len() + ROOM] {
    assert!(number.len() < ROOM, "a zero ends the number");
    let mut place = [0; MARK.len() + ROOM];
    let mut at = 0;
    while at < MARK.len() {
        place[at] = MARK.as_bytes()[at];
        at += 1;
    }
    let mut at = 0;
    while at < number.len() {
        place[MARK.len() + at] = number.as_bytes()[at];
        at += 1;
    }
    place
}

/// The number : `4.8.0`, `4.9.0-beta.1`.
///
/// It is read from the place as the program has it while it runs : behind a [`black_box`], or the compiler would write
/// what stood there when it compiled into whoever asks.
#[must_use]
#[inline(never)]
pub fn version() -> &'static str {
    let place: &'static [u8] = black_box(&PLACE);
    let number = place.get(MARK.len()..).and_then(|number| number.split(|byte| *byte == 0).next());
    number.and_then(|number| std::str::from_utf8(number).ok()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::{ROOM, version};

    #[test]
    fn the_number_is_the_one_of_the_workspace() {
        assert_eq!(version(), env!("CARGO_PKG_VERSION"));
        let number = version().split('-').next().unwrap_or_default();
        assert_eq!(number.split('.').filter(|part| part.parse::<u32>().is_ok()).count(), 3, "{}", version());
    }

    #[test]
    fn a_program_has_one_place_for_the_number() {
        // The bytes of this very program. (The mark is put together here : written out, it would be in them once more.)
        let mark = ["AM-VERSION", "-NUMBER:"].concat();
        let program = std::env::current_exe().and_then(std::fs::read).unwrap_or_default();
        let places: Vec<&[u8]> = program
            .windows(mark.len() + ROOM)
            .filter_map(|bytes| bytes.strip_prefix(mark.as_bytes()))
            .filter(|room| room.starts_with(version().as_bytes()))
            .collect();
        assert_eq!(places.len(), 1, "scripts/release/number.pl writes the number there");
        assert!(places.iter().all(|room| room[version().len()..].iter().all(|byte| *byte == 0)));
    }
}
