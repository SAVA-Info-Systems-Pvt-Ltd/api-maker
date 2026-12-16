//! CBOR (RFC 8949), as much of it as WebAuthn needs : what authenticators write (definite lengths, integers, byte and
//! text strings, arrays, maps, the simple values), read with a limit on depth and length.

use std::fmt;

/// A value of CBOR.
#[derive(Debug, Clone, PartialEq)]
pub enum Cbor {
    /// An integer (major types 0 and 1).
    Integer(i128),
    /// A byte string.
    Bytes(Vec<u8>),
    /// A text string.
    Text(String),
    /// An array.
    Array(Vec<Cbor>),
    /// A map, its pairs in the order they were written.
    Map(Vec<(Cbor, Cbor)>),
    /// A tagged value.
    Tag(u64, Box<Cbor>),
    /// `true` or `false`.
    Bool(bool),
    /// `null` or `undefined`.
    Null,
    /// A float.
    Float(f64),
}

/// What could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Malformed(pub &'static str);

impl fmt::Display for Malformed {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "malformed CBOR: {}", self.0)
    }
}

/// The most levels of arrays and maps in a value.
const MOST_DEPTH: usize = 16;

impl Cbor {
    /// The value of a map by an integer key (COSE : `1`, `3`, `-1`…).
    #[must_use]
    pub fn at(&self, key: i128) -> Option<&Self> {
        match self {
            Self::Map(pairs) => pairs.iter().find(|(found, _)| *found == Self::Integer(key)).map(|(_, value)| value),
            _ => None,
        }
    }

    /// The value of a map by a text key (`fmt`, `attStmt`, `authData`).
    #[must_use]
    pub fn named(&self, key: &str) -> Option<&Self> {
        match self {
            Self::Map(pairs) => {
                pairs.iter().find(|(found, _)| matches!(found, Self::Text(text) if text == key)).map(|(_, value)| value)
            }
            _ => None,
        }
    }

    /// The bytes of a byte string.
    #[must_use]
    pub fn bytes(&self) -> Option<&[u8]> {
        match self {
            Self::Bytes(bytes) => Some(bytes),
            _ => None,
        }
    }

    /// The text of a text string.
    #[must_use]
    pub fn text(&self) -> Option<&str> {
        match self {
            Self::Text(text) => Some(text),
            _ => None,
        }
    }

    /// The integer.
    #[must_use]
    pub fn integer(&self) -> Option<i128> {
        match self {
            Self::Integer(number) => Some(*number),
            _ => None,
        }
    }
}

/// Reads one value at the start of `bytes` : the value, and how many bytes it took.
///
/// # Errors
///
/// What is not CBOR, or not of the kinds read here (indefinite lengths).
pub fn decode_prefix(bytes: &[u8]) -> Result<(Cbor, usize), Malformed> {
    let mut at = 0;
    let value = read(bytes, &mut at, 0)?;
    Ok((value, at))
}

/// Reads a whole value : nothing may follow it.
///
/// # Errors
///
/// What is not CBOR, or has bytes after the value.
pub fn decode(bytes: &[u8]) -> Result<Cbor, Malformed> {
    let (value, used) = decode_prefix(bytes)?;
    if used != bytes.len() {
        return Err(Malformed("bytes after the value"));
    }
    Ok(value)
}

fn take<'a>(bytes: &'a [u8], at: &mut usize, count: usize) -> Result<&'a [u8], Malformed> {
    let end = at.checked_add(count).ok_or(Malformed("too long"))?;
    let taken = bytes.get(*at..end).ok_or(Malformed("cut short"))?;
    *at = end;
    Ok(taken)
}

/// The argument of a head : the number its additional information says.
fn argument(bytes: &[u8], at: &mut usize, info: u8) -> Result<u64, Malformed> {
    Ok(match info {
        0..=23 => u64::from(info),
        24 => u64::from(take(bytes, at, 1)?[0]),
        25 => u64::from(u16::from_be_bytes(take(bytes, at, 2)?.try_into().map_err(|_| Malformed("cut short"))?)),
        26 => u64::from(u32::from_be_bytes(take(bytes, at, 4)?.try_into().map_err(|_| Malformed("cut short"))?)),
        27 => u64::from_be_bytes(take(bytes, at, 8)?.try_into().map_err(|_| Malformed("cut short"))?),
        31 => return Err(Malformed("indefinite length")),
        _ => return Err(Malformed("reserved additional information")),
    })
}

fn length(bytes: &[u8], at: &mut usize, info: u8) -> Result<usize, Malformed> {
    let count = usize::try_from(argument(bytes, at, info)?).map_err(|_| Malformed("too long"))?;
    // No container holds more items than there are bytes left.
    if count > bytes.len().saturating_sub(*at) {
        return Err(Malformed("longer than the input"));
    }
    Ok(count)
}

fn read(bytes: &[u8], at: &mut usize, depth: usize) -> Result<Cbor, Malformed> {
    if depth > MOST_DEPTH {
        return Err(Malformed("too deep"));
    }
    let head = take(bytes, at, 1)?[0];
    let (major, info) = (head >> 5, head & 0x1f);
    Ok(match major {
        0 => Cbor::Integer(i128::from(argument(bytes, at, info)?)),
        1 => Cbor::Integer(-1 - i128::from(argument(bytes, at, info)?)),
        2 => {
            let count = length(bytes, at, info)?;
            Cbor::Bytes(take(bytes, at, count)?.to_vec())
        }
        3 => {
            let count = length(bytes, at, info)?;
            Cbor::Text(String::from_utf8(take(bytes, at, count)?.to_vec()).map_err(|_| Malformed("text not UTF-8"))?)
        }
        4 => {
            let count = length(bytes, at, info)?;
            let mut items = Vec::with_capacity(count);
            for _ in 0..count {
                items.push(read(bytes, at, depth + 1)?);
            }
            Cbor::Array(items)
        }
        5 => {
            let count = length(bytes, at, info)?;
            let mut pairs = Vec::with_capacity(count);
            for _ in 0..count {
                let key = read(bytes, at, depth + 1)?;
                let value = read(bytes, at, depth + 1)?;
                pairs.push((key, value));
            }
            Cbor::Map(pairs)
        }
        6 => {
            let tag = argument(bytes, at, info)?;
            Cbor::Tag(tag, Box::new(read(bytes, at, depth + 1)?))
        }
        _ => match info {
            20 => Cbor::Bool(false),
            21 => Cbor::Bool(true),
            22 | 23 => Cbor::Null,
            25 => {
                let half = u16::from_be_bytes(take(bytes, at, 2)?.try_into().map_err(|_| Malformed("cut short"))?);
                Cbor::Float(half_to_f64(half))
            }
            26 => Cbor::Float(f64::from(f32::from_be_bytes(
                take(bytes, at, 4)?.try_into().map_err(|_| Malformed("cut short"))?,
            ))),
            27 => Cbor::Float(f64::from_be_bytes(take(bytes, at, 8)?.try_into().map_err(|_| Malformed("cut short"))?)),
            _ => return Err(Malformed("unknown simple value")),
        },
    })
}

/// A float of 16 bits.
fn half_to_f64(half: u16) -> f64 {
    let exponent = i32::from((half >> 10) & 0x1f);
    let mantissa = f64::from(half & 0x3ff);
    let value = match exponent {
        0 => mantissa * 2_f64.powi(-24),
        31 => {
            if mantissa == 0.0 {
                f64::INFINITY
            } else {
                f64::NAN
            }
        }
        _ => (mantissa + 1024.0) * 2_f64.powi(exponent - 25),
    };
    if half & 0x8000 == 0 { value } else { -value }
}

/// Writes a value (definite lengths, the shortest heads) : what an authenticator writes.
#[must_use]
pub fn encode(value: &Cbor) -> Vec<u8> {
    let mut out = Vec::new();
    write(value, &mut out);
    out
}

fn head(major: u8, argument: u64, out: &mut Vec<u8>) {
    let major = major << 5;
    if argument < 24 {
        out.push(major | u8::try_from(argument).unwrap_or(0));
    } else if let Ok(byte) = u8::try_from(argument) {
        out.extend_from_slice(&[major | 24, byte]);
    } else if let Ok(short) = u16::try_from(argument) {
        out.push(major | 25);
        out.extend_from_slice(&short.to_be_bytes());
    } else if let Ok(word) = u32::try_from(argument) {
        out.push(major | 26);
        out.extend_from_slice(&word.to_be_bytes());
    } else {
        out.push(major | 27);
        out.extend_from_slice(&argument.to_be_bytes());
    }
}

fn write(value: &Cbor, out: &mut Vec<u8>) {
    match value {
        Cbor::Integer(number) if *number >= 0 => head(0, u64::try_from(*number).unwrap_or(u64::MAX), out),
        Cbor::Integer(number) => head(1, u64::try_from(-1 - *number).unwrap_or(u64::MAX), out),
        Cbor::Bytes(bytes) => {
            head(2, bytes.len() as u64, out);
            out.extend_from_slice(bytes);
        }
        Cbor::Text(text) => {
            head(3, text.len() as u64, out);
            out.extend_from_slice(text.as_bytes());
        }
        Cbor::Array(items) => {
            head(4, items.len() as u64, out);
            for item in items {
                write(item, out);
            }
        }
        Cbor::Map(pairs) => {
            head(5, pairs.len() as u64, out);
            for (key, item) in pairs {
                write(key, out);
                write(item, out);
            }
        }
        Cbor::Tag(tag, inner) => {
            head(6, *tag, out);
            write(inner, out);
        }
        Cbor::Bool(flag) => out.push(if *flag { 0xf5 } else { 0xf4 }),
        Cbor::Null => out.push(0xf6),
        Cbor::Float(number) => {
            out.push(0xfb);
            out.extend_from_slice(&number.to_be_bytes());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Examples of RFC 8949, appendix A.
    #[test]
    fn the_examples_of_the_rfc_are_read() {
        let read = |hex_text: &str| decode(&hex::decode(hex_text).unwrap()).unwrap();
        assert_eq!(read("00"), Cbor::Integer(0));
        assert_eq!(read("17"), Cbor::Integer(23));
        assert_eq!(read("1818"), Cbor::Integer(24));
        assert_eq!(read("1903e8"), Cbor::Integer(1000));
        assert_eq!(read("1b000000e8d4a51000"), Cbor::Integer(1_000_000_000_000));
        assert_eq!(read("20"), Cbor::Integer(-1));
        assert_eq!(read("3863"), Cbor::Integer(-100));
        assert_eq!(read("f93c00"), Cbor::Float(1.0));
        assert_eq!(read("f97bff"), Cbor::Float(65504.0));
        assert_eq!(read("fb3ff199999999999a"), Cbor::Float(1.1));
        assert_eq!(read("f4"), Cbor::Bool(false));
        assert_eq!(read("f6"), Cbor::Null);
        assert_eq!(read("4401020304"), Cbor::Bytes(vec![1, 2, 3, 4]));
        assert_eq!(read("6449455446"), Cbor::Text("IETF".to_owned()));
        assert_eq!(read("62c3bc"), Cbor::Text("\u{fc}".to_owned()));
        assert_eq!(
            read("8301820203820405"),
            Cbor::Array(vec![
                Cbor::Integer(1),
                Cbor::Array(vec![Cbor::Integer(2), Cbor::Integer(3)]),
                Cbor::Array(vec![Cbor::Integer(4), Cbor::Integer(5)])
            ])
        );
        let map = read("a26161016162820203");
        assert_eq!(map.named("a"), Some(&Cbor::Integer(1)));
        assert_eq!(read("c11a514b67b0"), Cbor::Tag(1, Box::new(Cbor::Integer(1_363_896_240))));
    }

    #[test]
    fn what_is_not_cbor_is_refused() {
        assert_eq!(decode(&[]), Err(Malformed("cut short")));
        assert_eq!(decode(&[0x44, 1, 2]), Err(Malformed("longer than the input")));
        assert_eq!(decode(&[0x5f, 0x41, 1, 0xff]), Err(Malformed("indefinite length")));
        assert_eq!(decode(&[0x01, 0x02]), Err(Malformed("bytes after the value")));
        assert_eq!(decode(&[0x62, 0xff, 0xfe]), Err(Malformed("text not UTF-8")));
        // A thousand arrays inside each other.
        let mut deep = vec![0x81_u8; 1000];
        deep.push(0x00);
        assert_eq!(decode(&deep), Err(Malformed("too deep")));
        // An array which says it holds more items than there are bytes.
        assert_eq!(decode(&[0x9a, 0xff, 0xff, 0xff, 0xff]), Err(Malformed("longer than the input")));
        let (value, used) = decode_prefix(&[0x01, 0x02]).unwrap();
        assert_eq!((value, used), (Cbor::Integer(1), 1));
    }

    #[test]
    fn what_is_written_reads_back() {
        let value = Cbor::Map(vec![
            (Cbor::Integer(1), Cbor::Integer(2)),
            (Cbor::Integer(-1), Cbor::Integer(1)),
            (Cbor::Integer(-2), Cbor::Bytes(vec![7; 32])),
            (Cbor::Text("fmt".to_owned()), Cbor::Text("none".to_owned())),
            (Cbor::Text("big".to_owned()), Cbor::Integer(70_000)),
            (Cbor::Text("list".to_owned()), Cbor::Array(vec![Cbor::Bool(true), Cbor::Null])),
        ]);
        let written = encode(&value);
        assert_eq!(decode(&written).unwrap(), value);
        assert_eq!(value.at(-2).and_then(Cbor::bytes).map(<[u8]>::len), Some(32));
        assert_eq!(hex::encode(encode(&Cbor::Integer(-100))), "3863");
        assert_eq!(hex::encode(encode(&Cbor::Integer(1000))), "1903e8");
    }
}
