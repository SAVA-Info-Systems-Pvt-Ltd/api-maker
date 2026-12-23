//! A name for the sources a program of API Maker was built from.
//!
//! The server and the agent of its sandboxes (the addon of Node.js, crate `am-napi`) are two programs built from
//! this one workspace, at two moments and for two machines : the server for the machine it runs on, the agent for the
//! machine of the containers. An agent answers requests in the place of its server, with its own copy of the same
//! code : one built from other sources would answer differently. So each program carries the name of its sources
//! ([`BUILD`]), and a server starts only the agents which carry its own.
//!
//! The name is made when this crate is built (`build.rs`) : a hash of every source of the workspace (the `src` and
//! `assets` of each crate, their manifests, the patched drivers of `vendor`, `Cargo.lock`), whatever folder the
//! workspace is in.
//!
//! [`BUILD`] and [`MARKED`] are statics : the code of what reads them holds their place, not the name, so other sources
//! compile this crate again and nothing of the crates which only read the name.

/// The name of the sources this program was built from : sixteen hexadecimal digits.
pub static BUILD: &str = env!("AM_BUILD");

/// What the name stands behind in the bytes of a program which carries it ([`MARKED`]).
pub const MARK: &str = "AM-BUILD-NAME:";

/// The name as a program carries it in its bytes, to be read without running the program ([`of_program`]).
pub static MARKED: &str = concat!("AM-BUILD-NAME:", env!("AM_BUILD"), ":");

/// The name of the sources a program was built from, read from its bytes. `None` for a program which carries none.
#[must_use]
pub fn of_program(program: &[u8]) -> Option<&str> {
    let mark = MARK.as_bytes();
    let mut from = 0;
    while let Some(at) = program[from..].windows(mark.len()).position(|window| window == mark) {
        let start = from + at + mark.len();
        let name = program.get(start..start + 16).filter(|name| name.iter().all(u8::is_ascii_hexdigit));
        if let (Some(name), Some(b':')) = (name, program.get(start + 16)) {
            return std::str::from_utf8(name).ok();
        }
        from = start;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_name_of_a_build_is_sixteen_hexadecimal_digits() {
        assert_eq!(BUILD.len(), 16, "{BUILD}");
        assert!(BUILD.bytes().all(|digit| digit.is_ascii_hexdigit()), "{BUILD}");
    }

    #[test]
    fn a_program_carries_the_name_of_its_sources() {
        let mut program = b"\x7fELF...AM-BUILD-NAME:not a name...".to_vec();
        assert_eq!(of_program(&program), None);
        program.extend_from_slice(MARKED.as_bytes());
        program.extend_from_slice(b"more");
        assert_eq!(of_program(&program), Some(BUILD));
        assert_eq!(of_program(b"AM-BUILD-NAME:0123456789abcdef"), None, "cut short");
        assert_eq!(of_program(b""), None);
    }
}
