//! Files of the sources which are a part of a program, packed.
//!
//! What `include_str!` puts into a program is there as it was written. Most of these texts are read now and then : the
//! sources of the runners when an image of a sandbox is built, the declarations of the code editors when the admin panel
//! is open, the statements of a database when it is made. Packed (Brotli) they take a sixth of their place, and one is
//! unpacked, some hundred MB in a second, when it is asked for.
//!
//! The build script of a crate packs its files ([`build::pack`], the feature `build`), and [`packed!`] takes one into the
//! program where `include_str!` stood :
//!
//! ```ignore
//! // build.rs
//! fn main() {
//!     am_packed::build::pack(&["assets"]);
//! }
//! // src/lib.rs
//! static RUNNER: Packed = am_packed::packed!("assets/runner.js");
//! let text = RUNNER.text();
//! ```
//!
//! Not for what a request reads : that stays as it is, in the pages of the program.

#[cfg(feature = "build")]
pub mod build;

use std::borrow::Cow;

/// How a file is in the program : the first byte says it.
const AS_IT_IS: u8 = 0;
const BROTLI: u8 = 1;

/// A file which is a part of the program, as [`build::pack`] left it : taken in by [`packed!`].
#[derive(Clone, Copy)]
pub struct Packed(&'static [u8]);

impl Packed {
    /// A file as the build script left it.
    #[must_use]
    pub const fn new(file: &'static [u8]) -> Self {
        Self(file)
    }

    /// The bytes of the file.
    ///
    /// # Panics
    ///
    /// When the program itself is damaged : what is unpacked was packed when it was built.
    #[must_use]
    pub fn bytes(self) -> Cow<'static, [u8]> {
        match self.0.split_first() {
            Some((&AS_IT_IS, file)) => Cow::Borrowed(file),
            Some((&BROTLI, file)) => Cow::Owned(unpacked(file)),
            _ => panic!("a file of this program can not be read"),
        }
    }

    /// The text of the file.
    ///
    /// # Panics
    ///
    /// See [`Packed::bytes`].
    #[must_use]
    pub fn text(self) -> Cow<'static, str> {
        let text = match self.bytes() {
            Cow::Borrowed(bytes) => std::str::from_utf8(bytes).ok().map(Cow::Borrowed),
            Cow::Owned(bytes) => String::from_utf8(bytes).ok().map(Cow::Owned),
        };
        text.unwrap_or_else(|| panic!("a file of this program is no text"))
    }
}

impl std::fmt::Debug for Packed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Packed({} bytes)", self.0.len())
    }
}

/// A file [`BROTLI`] packed : its size first (4 bytes, little endian), so its place is taken once.
fn unpacked(file: &[u8]) -> Vec<u8> {
    let (size, packed) = file.split_first_chunk::<4>().unwrap_or_else(|| panic!("a file of this program is cut short"));
    let size = u32::from_le_bytes(*size) as usize;
    let mut out = Vec::with_capacity(size);
    let read = brotli::BrotliDecompress(&mut &*packed, &mut out);
    assert!(read.is_ok() && out.len() == size, "a file of this program can not be unpacked");
    out
}

/// A file of the crate which its build script packed ([`build::pack`]), by its path from the folder of the crate.
#[macro_export]
macro_rules! packed {
    ($path:expr) => {
        $crate::Packed::new(include_bytes!(concat!(env!("OUT_DIR"), "/packed/", $path)))
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_which_is_not_packed_is_not_copied() {
        let file = Packed::new(b"\0a text");
        assert!(matches!(file.bytes(), Cow::Borrowed(b"a text")));
        assert!(matches!(file.text(), Cow::Borrowed("a text")));
        assert_eq!(Packed::new(b"\0").text(), "", "an empty file");
    }

    #[test]
    #[should_panic(expected = "can not be read")]
    fn a_file_the_build_script_did_not_leave_is_none() {
        let _ = Packed::new(b"").bytes();
    }

    #[cfg(feature = "build")]
    #[test]
    fn what_was_packed_is_unpacked_as_it_was() {
        let texts = [String::new(), "é".to_owned(), "a text which says a text ".repeat(4000)];
        for text in &texts {
            for packs in [false, true] {
                let left: &'static [u8] = build::left(text.as_bytes(), packs).leak();
                assert_eq!(Packed::new(left).text(), *text);
                assert_eq!(*Packed::new(left).bytes(), *text.as_bytes());
            }
        }
        assert!(build::left(texts[2].as_bytes(), true).len() < 200);
        // Bytes a compressor makes nothing of stay as they are : they are not unpacked for nothing.
        let noise: Vec<u8> = (0..4096_u32).map(|at| (at.wrapping_mul(2_654_435_761) >> 24) as u8).collect();
        assert!(build::left(&noise, true).len() <= noise.len() + 1);
    }
}
