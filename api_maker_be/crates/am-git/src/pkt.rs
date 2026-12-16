//! pkt-lines : the frames of the smart protocol (4 hexadecimal digits of length, then the bytes).

use crate::{Error, Result};

/// A line as a pkt-line.
#[must_use]
pub fn encode(line: &[u8]) -> Vec<u8> {
    let mut bytes = format!("{:04x}", line.len() + 4).into_bytes();
    bytes.extend_from_slice(line);
    bytes
}

/// The flush packet.
pub const FLUSH: &[u8] = b"0000";

/// A frame read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pkt<'a> {
    /// The bytes of a line.
    Data(&'a [u8]),
    /// `0000`
    Flush,
    /// `0001` and `0002` of protocol version 2.
    Delimiter,
}

/// Reads the frames of bytes one after the other.
#[derive(Debug)]
pub struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    /// A reader of bytes from their start.
    #[must_use]
    pub fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, at: 0 }
    }

    /// What is left after the frames read.
    #[must_use]
    pub fn rest(&self) -> &'a [u8] {
        &self.bytes[self.at..]
    }

    /// The next frame, `None` at the end of the bytes.
    ///
    /// # Errors
    ///
    /// [`Error::Corrupt`] for a length which is no number or which goes past the end.
    pub fn next_pkt(&mut self) -> Result<Option<Pkt<'a>>> {
        if self.at >= self.bytes.len() {
            return Ok(None);
        }
        let corrupt = || Error::Corrupt("The answer of the remote is not made of pkt-lines.".to_owned());
        let head = self.bytes.get(self.at..self.at + 4).ok_or_else(corrupt)?;
        let length =
            usize::from_str_radix(std::str::from_utf8(head).map_err(|_| corrupt())?, 16).map_err(|_| corrupt())?;
        match length {
            0 => {
                self.at += 4;
                Ok(Some(Pkt::Flush))
            }
            1 | 2 => {
                self.at += 4;
                Ok(Some(Pkt::Delimiter))
            }
            3 => Err(corrupt()),
            _ => {
                let data = self.bytes.get(self.at + 4..self.at + length).ok_or_else(corrupt)?;
                self.at += length;
                Ok(Some(Pkt::Data(data)))
            }
        }
    }
}

/// A line of text without its line feed (clients ignore it).
#[must_use]
pub fn text(data: &[u8]) -> String {
    let data = data.strip_suffix(b"\n").unwrap_or(data);
    String::from_utf8_lossy(data).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_are_framed_and_read_back() {
        let mut bytes = encode(b"want abc\n");
        assert_eq!(&bytes[..4], b"000d");
        bytes.extend_from_slice(FLUSH);
        bytes.extend_from_slice(&encode(b"done\n"));
        let mut reader = Reader::new(&bytes);
        assert_eq!(reader.next_pkt().expect("a frame"), Some(Pkt::Data(b"want abc\n")));
        assert_eq!(reader.next_pkt().expect("a frame"), Some(Pkt::Flush));
        assert_eq!(
            reader.next_pkt().expect("a frame").map(|pkt| match pkt {
                Pkt::Data(data) => text(data),
                _ => String::new(),
            }),
            Some("done".to_owned())
        );
        assert_eq!(reader.next_pkt().expect("the end"), None);
        assert!(Reader::new(b"00zz").next_pkt().is_err());
    }
}
