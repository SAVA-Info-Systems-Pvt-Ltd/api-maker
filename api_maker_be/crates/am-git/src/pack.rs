//! Packs : how the objects travel. A pack the remote sends is read whole (with its deltas against objects of the
//! same pack or of the repository), and a pack of whole objects is written for a push.

use std::collections::HashMap;
use std::io::Write as _;

use flate2::{Compression, Decompress, FlushDecompress, Status};
use sha1::{Digest, Sha1};

use crate::object::Kind;
use crate::oid::Oid;
use crate::{Error, Result};

/// An object : its kind and its bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Object {
    /// The kind of the object.
    pub kind: Kind,
    /// Its bytes, without the header.
    pub data: Vec<u8>,
}

fn corrupt(what: &str) -> Error {
    Error::Corrupt(format!("The pack is corrupt : {what}."))
}

/// What an entry of a pack is before its deltas are applied.
enum Entry {
    Whole(Kind, Vec<u8>),
    /// A delta against the entry which starts that many bytes before this one.
    OfsDelta(usize, Vec<u8>),
    /// A delta against an object by its id.
    RefDelta(Oid, Vec<u8>),
}

/// The most bytes the objects of one pack may be together. What a remote sends is kept in memory : this is the
/// end of what is taken from one answer, twice the most bytes the answer itself may have.
const MOST_MADE: u64 = 4 * 1024 * 1024 * 1024;

/// The room taken at once for what an entry says it holds. What a pack says of a size is not believed before the
/// bytes are there : beyond this, the room grows as the bytes come.
const ROOM_AT_ONCE: usize = 1024 * 1024;

fn too_much() -> Error {
    Error::Corrupt(format!("The pack is too large : its objects are more than {} GiB together.", MOST_MADE >> 30))
}

/// The bytes which may still be made, as a size (all of them where a size is wider).
fn left_of(left: u64) -> usize {
    usize::try_from(left).unwrap_or(usize::MAX)
}

/// What is left of the room of a pack once `made` bytes more are kept.
fn left_after(left: u64, made: usize) -> Result<u64> {
    u64::try_from(made).ok().and_then(|made| left.checked_sub(made)).ok_or_else(too_much)
}

/// Inflates the zlib stream at the start of `bytes`, which is said to make `size` bytes : its bytes, and how many
/// bytes of `bytes` it took. A stream which makes more or fewer bytes than said is no entry of a pack.
fn inflate(bytes: &[u8], size: usize) -> Result<(Vec<u8>, usize)> {
    let mut decompress = Decompress::new(true);
    // One byte more than said : a stream which goes on past its size is seen, and not followed.
    let most = size.saturating_add(1);
    let mut out = Vec::with_capacity(most.min(ROOM_AT_ONCE));
    loop {
        if out.len() > size {
            return Err(corrupt("an entry is longer than it says"));
        }
        if out.capacity() == out.len() {
            out.reserve_exact((most - out.len()).min(out.len().max(4096)));
        }
        #[expect(clippy::cast_possible_truncation, reason = "within the bytes of the pack")]
        let consumed = decompress.total_in() as usize;
        let status = decompress
            .decompress_vec(&bytes[consumed..], &mut out, FlushDecompress::None)
            .map_err(|error| corrupt(&error.to_string()))?;
        #[expect(clippy::cast_possible_truncation, reason = "within the bytes of the pack")]
        let consumed_now = decompress.total_in() as usize;
        match status {
            Status::StreamEnd if out.len() == size => return Ok((out, consumed_now)),
            Status::StreamEnd => return Err(corrupt("an entry is not as long as it says")),
            Status::Ok | Status::BufError => {
                if consumed_now >= bytes.len() && out.len() < out.capacity() {
                    return Err(corrupt("a stream of zlib ends early"));
                }
                if consumed_now == consumed && out.len() < out.capacity() {
                    return Err(corrupt("a stream of zlib does not go on"));
                }
            }
        }
    }
}

/// A size with 7 bits more at `shift` : `None` for bits no size has room for.
fn with_bits(size: usize, byte: u8, shift: u32) -> Option<usize> {
    let bits = usize::from(byte & 0x7f);
    let moved = bits.checked_shl(shift).filter(|moved| moved >> shift == bits)?;
    Some(size | moved)
}

/// The size of a delta's base or result : a little-endian varint of 7 bits.
fn delta_size(delta: &[u8], at: &mut usize) -> Result<usize> {
    let mut size = 0_usize;
    let mut shift = 0;
    loop {
        let byte = *delta.get(*at).ok_or_else(|| corrupt("a delta ends early"))?;
        *at += 1;
        size = with_bits(size, byte, shift).ok_or_else(|| corrupt("a size of a delta is no size"))?;
        shift += 7;
        if byte & 0x80 == 0 {
            return Ok(size);
        }
    }
}

/// The bytes a delta makes of its base.
///
/// # Errors
///
/// [`Error::Corrupt`] for a delta which does not fit its base.
pub fn apply_delta(base: &[u8], delta: &[u8]) -> Result<Vec<u8>> {
    applied(base, delta, usize::MAX)
}

/// [`apply_delta`], for a result of `most` bytes at most.
fn applied(base: &[u8], delta: &[u8], most: usize) -> Result<Vec<u8>> {
    let mut at = 0;
    let base_size = delta_size(delta, &mut at)?;
    if base_size != base.len() {
        return Err(corrupt("a delta is not made for its base"));
    }
    let result_size = delta_size(delta, &mut at)?;
    if result_size > most {
        return Err(too_much());
    }
    let longer = || corrupt("a delta does not make the size it says");
    // The size a delta says is not believed before its bytes are there : room for a result about as long as its
    // base, which grows when the copies ask for more.
    let mut out = Vec::with_capacity(result_size.min(base.len().saturating_add(delta.len())));
    while at < delta.len() {
        let op = delta[at];
        at += 1;
        if op & 0x80 != 0 {
            // Copy from the base : the bytes of the offset and of the size which are there.
            let mut offset = 0_usize;
            let mut size = 0_usize;
            for bit in 0..4 {
                if op & (1 << bit) != 0 {
                    offset |= usize::from(*delta.get(at).ok_or_else(|| corrupt("a copy ends early"))?) << (8 * bit);
                    at += 1;
                }
            }
            for bit in 0..3 {
                if op & (0x10 << bit) != 0 {
                    size |= usize::from(*delta.get(at).ok_or_else(|| corrupt("a copy ends early"))?) << (8 * bit);
                    at += 1;
                }
            }
            if size == 0 {
                size = 0x10000;
            }
            let copied = offset
                .checked_add(size)
                .and_then(|end| base.get(offset..end))
                .ok_or_else(|| corrupt("a copy goes past its base"))?;
            if copied.len() > result_size - out.len() {
                return Err(longer());
            }
            out.extend_from_slice(copied);
        } else if op != 0 {
            let inserted = delta.get(at..at + usize::from(op)).ok_or_else(|| corrupt("an insert ends early"))?;
            if inserted.len() > result_size - out.len() {
                return Err(longer());
            }
            out.extend_from_slice(inserted);
            at += usize::from(op);
        } else {
            return Err(corrupt("a delta has an instruction 0"));
        }
    }
    if out.len() != result_size {
        return Err(longer());
    }
    Ok(out)
}

/// The objects of a pack, by their ids. `known` gives the objects a delta may be against which are not in the pack.
///
/// # Errors
///
/// [`Error::Corrupt`] for a pack which is not what git writes, a delta whose base is not there, or objects which
/// are more than 4 GiB together.
pub fn read(pack: &[u8], known: &dyn Fn(&Oid) -> Option<Object>) -> Result<HashMap<Oid, Object>> {
    read_within(pack, known, MOST_MADE)
}

/// [`read`], for objects of `most` bytes together at most.
fn read_within(pack: &[u8], known: &dyn Fn(&Oid) -> Option<Object>, most: u64) -> Result<HashMap<Oid, Object>> {
    if pack.len() < 32 || &pack[..4] != b"PACK" {
        return Err(corrupt("it does not start with PACK"));
    }
    let version = u32::from_be_bytes([pack[4], pack[5], pack[6], pack[7]]);
    if version != 2 && version != 3 {
        return Err(corrupt("its version is not 2"));
    }
    let count = u32::from_be_bytes([pack[8], pack[9], pack[10], pack[11]]) as usize;
    // The entries end where the checksum starts : none of them is read past it.
    let (body, checksum) = pack.split_at(pack.len() - 20);
    let mut hasher = Sha1::new();
    hasher.update(body);
    if hasher.finalize().as_slice() != checksum {
        return Err(corrupt("its checksum is wrong"));
    }
    // An entry is a byte at least : a pack which says it has more of them than bytes says so wrongly.
    if count > body.len() - 12 {
        return Err(corrupt("it has fewer entries than it says"));
    }

    // What the objects may still take, of all the pack may make.
    let mut left = most;
    let mut entries: Vec<(usize, Entry)> = Vec::new();
    let mut at = 12;
    for _ in 0..count {
        let start = at;
        let mut byte = *body.get(at).ok_or_else(|| corrupt("an entry ends early"))?;
        at += 1;
        let kind = (byte >> 4) & 0x07;
        let mut size = usize::from(byte & 0x0f);
        let mut shift = 4;
        while byte & 0x80 != 0 {
            byte = *body.get(at).ok_or_else(|| corrupt("an entry ends early"))?;
            at += 1;
            size = with_bits(size, byte, shift).ok_or_else(|| corrupt("a size of an entry is no size"))?;
            shift += 7;
        }
        if size > left_of(left) {
            return Err(too_much());
        }
        let entry = match kind {
            6 => {
                // The distance back : big-endian, each next byte adding one more.
                let mut byte = *body.get(at).ok_or_else(|| corrupt("an offset ends early"))?;
                at += 1;
                let mut distance = usize::from(byte & 0x7f);
                while byte & 0x80 != 0 {
                    byte = *body.get(at).ok_or_else(|| corrupt("an offset ends early"))?;
                    at += 1;
                    distance = distance
                        .checked_add(1)
                        .and_then(|distance| distance.checked_mul(128))
                        .map(|distance| distance | usize::from(byte & 0x7f))
                        .ok_or_else(|| corrupt("an offset goes before the pack"))?;
                }
                let (data, used) = inflate(&body[at..], size)?;
                at += used;
                Entry::OfsDelta(
                    start.checked_sub(distance).ok_or_else(|| corrupt("an offset goes before the pack"))?,
                    data,
                )
            }
            7 => {
                let base = Oid::from_bytes(body.get(at..at + 20).ok_or_else(|| corrupt("a base ends early"))?)
                    .ok_or_else(|| corrupt("a base is no id"))?;
                at += 20;
                let (data, used) = inflate(&body[at..], size)?;
                at += used;
                Entry::RefDelta(base, data)
            }
            kind => {
                let kind = Kind::of_pack_type(kind).ok_or_else(|| corrupt("an entry is of no kind"))?;
                let (data, used) = inflate(&body[at..], size)?;
                at += used;
                Entry::Whole(kind, data)
            }
        };
        left = left_after(left, size)?;
        entries.push((start, entry));
    }

    // Deltas are applied once their base is known, which can take several rounds. An object is kept once, by its
    // id : an entry is found by where it starts through the id of what it made.
    let mut by_offset: HashMap<usize, Oid> = HashMap::with_capacity(entries.len());
    let mut objects: HashMap<Oid, Object> = HashMap::with_capacity(entries.len());
    let mut pending: Vec<(usize, Entry)> = Vec::new();
    for (start, entry) in entries {
        match entry {
            Entry::Whole(kind, data) => {
                let oid = Oid::of(kind.name(), &data);
                objects.insert(oid, Object { kind, data });
                by_offset.insert(start, oid);
            }
            delta => pending.push((start, delta)),
        }
    }
    while !pending.is_empty() {
        let before = pending.len();
        let mut waiting = Vec::new();
        for (start, entry) in pending {
            let outside;
            let base = match &entry {
                Entry::OfsDelta(offset, _) => by_offset.get(offset).and_then(|oid| objects.get(oid)),
                Entry::RefDelta(oid, _) => match objects.get(oid) {
                    Some(base) => Some(base),
                    None => {
                        outside = known(oid);
                        outside.as_ref()
                    }
                },
                Entry::Whole(..) => None,
            };
            let Some(base) = base else {
                waiting.push((start, entry));
                continue;
            };
            let (Entry::OfsDelta(_, delta) | Entry::RefDelta(_, delta)) = &entry else { continue };
            let object = Object { kind: base.kind, data: applied(&base.data, delta, left_of(left))? };
            left = left_after(left, object.data.len())?;
            let oid = Oid::of(object.kind.name(), &object.data);
            objects.insert(oid, object);
            by_offset.insert(start, oid);
        }
        if waiting.len() == before {
            return Err(corrupt("a delta has no base"));
        }
        pending = waiting;
    }
    Ok(objects)
}

/// A pack of whole objects (version 2), as a push sends it.
#[must_use]
pub fn write(objects: &[(Oid, &Object)]) -> Vec<u8> {
    let mut pack = b"PACK".to_vec();
    pack.extend_from_slice(&2_u32.to_be_bytes());
    #[expect(clippy::cast_possible_truncation, reason = "a push of fewer than 4 billion objects")]
    pack.extend_from_slice(&(objects.len() as u32).to_be_bytes());
    for (_, object) in objects {
        let mut size = object.data.len();
        let mut byte = (object.kind.pack_type() << 4) | u8::try_from(size & 0x0f).unwrap_or(0);
        size >>= 4;
        while size > 0 {
            pack.push(byte | 0x80);
            byte = u8::try_from(size & 0x7f).unwrap_or(0);
            size >>= 7;
        }
        pack.push(byte);
        let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), Compression::default());
        // Writing into a vector does not fail.
        let _written = encoder.write_all(&object.data);
        pack.extend_from_slice(&encoder.finish().unwrap_or_default());
    }
    let mut hasher = Sha1::new();
    hasher.update(&pack);
    pack.extend_from_slice(&hasher.finalize());
    pack
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The bytes of an entry : its kind, the size it says, what comes before its stream (how far back its base is,
    /// or the id of its base), and its bytes deflated.
    fn entry(kind: u8, said: usize, before: &[u8], data: &[u8]) -> Vec<u8> {
        let mut size = said;
        let mut byte = (kind << 4) | u8::try_from(size & 0x0f).expect("4 bits");
        size >>= 4;
        let mut bytes = Vec::new();
        while size > 0 {
            bytes.push(byte | 0x80);
            byte = u8::try_from(size & 0x7f).expect("7 bits");
            size >>= 7;
        }
        bytes.push(byte);
        bytes.extend_from_slice(before);
        let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(data).expect("written");
        bytes.extend_from_slice(&encoder.finish().expect("deflated"));
        bytes
    }

    /// A pack of entries, with the count it says and its checksum.
    fn pack_of(said: u32, entries: &[Vec<u8>]) -> Vec<u8> {
        let mut pack = b"PACK".to_vec();
        pack.extend_from_slice(&2_u32.to_be_bytes());
        pack.extend_from_slice(&said.to_be_bytes());
        for entry in entries {
            pack.extend_from_slice(entry);
        }
        let mut hasher = Sha1::new();
        hasher.update(&pack);
        pack.extend_from_slice(&hasher.finalize());
        pack
    }

    /// What `read` refuses a pack with.
    fn refusal(pack: &[u8]) -> String {
        read(pack, &|_| None).expect_err("refused").to_string()
    }

    /// base 11, result 16 : copy 0..5, insert ", git", copy 5..11
    fn greeting_delta() -> Vec<u8> {
        let mut delta = vec![11, 16];
        delta.extend_from_slice(&[0x90, 5]);
        delta.extend_from_slice(&[5]);
        delta.extend_from_slice(b", git");
        delta.extend_from_slice(&[0x91, 5, 6]);
        delta
    }

    #[test]
    fn a_pack_written_is_read_back() {
        let blob = Object { kind: Kind::Blob, data: b"hello\n".to_vec() };
        let big = Object { kind: Kind::Blob, data: vec![b'x'; 70_000] };
        let objects = [(Oid::of("blob", &blob.data), &blob), (Oid::of("blob", &big.data), &big)];
        let pack = write(&objects);
        let read = read(&pack, &|_| None).expect("a pack");
        assert_eq!(read.len(), 2);
        assert_eq!(read.get(&Oid::of("blob", b"hello\n")), Some(&blob));
        let mut broken = pack;
        broken[20] ^= 1;
        assert!(super::read(&broken, &|_| None).is_err());
    }

    #[test]
    fn deltas_copy_and_insert() {
        let base = b"hello world";
        let delta = greeting_delta();
        assert_eq!(apply_delta(base, &delta).expect("applied"), b"hello, git world");
        assert!(apply_delta(b"short", &delta).is_err());
    }

    #[test]
    fn the_deltas_of_a_pack_are_against_what_comes_before_what_is_named_and_what_is_known() {
        let base = entry(3, 11, &[], b"hello world");
        let delta = greeting_delta();
        // The second entry : its base starts as many bytes before it as the first entry is long.
        let by_offset = entry(6, delta.len(), &[u8::try_from(base.len()).expect("a short entry")], &delta);
        // The third is a delta against what the second made (by its id), and comes before nothing it needs :
        // base 16, result 5, copy 0..5.
        let greeting = Oid::of("blob", b"hello, git world");
        let short = [16, 5, 0x90, 5];
        let by_id = entry(7, short.len(), &greeting.0, &short);
        // The fourth is against an object the pack does not have : base 3, result 6, copy 0..3 twice.
        let outside = Object { kind: Kind::Tree, data: b"abc".to_vec() };
        let outside_id = Oid::of("tree", &outside.data);
        let twice = [3, 6, 0x90, 3, 0x90, 3];
        let against_known = entry(7, twice.len(), &outside_id.0, &twice);

        // The delta by id first : it waits a round for its base.
        let pack = pack_of(4, &[base.clone(), by_offset, against_known, by_id.clone()]);
        let known = |oid: &Oid| (*oid == outside_id).then(|| outside.clone());
        let objects = read(&pack, &known).expect("a pack");
        assert_eq!(objects.len(), 4);
        assert_eq!(
            objects.get(&Oid::of("blob", b"hello world")).map(|object| object.data.as_slice()),
            Some(&b"hello world"[..])
        );
        assert_eq!(objects.get(&greeting).map(|object| object.kind), Some(Kind::Blob));
        assert_eq!(objects.get(&Oid::of("blob", b"hello")).map(|object| object.data.as_slice()), Some(&b"hello"[..]));
        // What a delta makes is of the kind of its base.
        assert_eq!(objects.get(&Oid::of("tree", b"abcabc")).map(|object| object.kind), Some(Kind::Tree));

        // A base which is nowhere.
        let pack = pack_of(2, &[base, by_id]);
        assert_eq!(refusal(&pack), "The pack is corrupt : a delta has no base.");
        // A base which would start before the pack.
        let pack = pack_of(1, &[entry(6, delta.len(), &[100], &delta)]);
        assert_eq!(refusal(&pack), "The pack is corrupt : an offset goes before the pack.");
    }

    #[test]
    fn a_size_a_pack_only_says_takes_no_room() {
        // An entry of three bytes which says it is of 2^60 : before, the room was taken as said, and a process which
        // asks for that much is ended by the system.
        let pack = pack_of(1, &[entry(3, 1 << 60, &[], b"abc")]);
        assert_eq!(refusal(&pack), "The pack is too large : its objects are more than 4 GiB together.");
        // One which says 3 GiB, the pack may hold as much : read as far as its bytes go.
        let pack = pack_of(1, &[entry(3, 3 << 30, &[], b"abc")]);
        assert_eq!(refusal(&pack), "The pack is corrupt : an entry is not as long as it says.");
        // One which says less than it holds.
        let pack = pack_of(1, &[entry(3, 3, &[], &[b'x'; 5000])]);
        assert_eq!(refusal(&pack), "The pack is corrupt : an entry is longer than it says.");
        // Four billion entries, in a pack of a few bytes.
        let pack = pack_of(u32::MAX, &[entry(3, 3, &[], b"abc")]);
        assert_eq!(refusal(&pack), "The pack is corrupt : it has fewer entries than it says.");
        // A size which goes on for more bits than a size has.
        let mut endless = vec![0xb0];
        endless.extend_from_slice(&[0xff; 12]);
        endless.push(0x01);
        assert_eq!(refusal(&pack_of(1, &[endless])), "The pack is corrupt : a size of an entry is no size.");
        // A size which goes on into the checksum : the entries end before it.
        assert_eq!(refusal(&pack_of(1, &[vec![0xb0]])), "The pack is corrupt : an entry ends early.");
        // A way back which goes on for more bits than a place has.
        let mut far = vec![0x60];
        far.extend_from_slice(&[0xff; 12]);
        far.push(0x01);
        assert_eq!(refusal(&pack_of(1, &[far])), "The pack is corrupt : an offset goes before the pack.");

        // A delta which says it makes 2^62 bytes, and one whose sizes go on without an end.
        let mut delta = vec![3];
        delta.extend_from_slice(&[0xff; 8]);
        delta.push(0x3f);
        delta.extend_from_slice(&[0x90, 3]);
        assert_eq!(
            apply_delta(b"abc", &delta).expect_err("refused").to_string(),
            "The pack is corrupt : a delta does not make the size it says."
        );
        assert_eq!(
            apply_delta(b"abc", &[0xff; 20]).expect_err("refused").to_string(),
            "The pack is corrupt : a size of a delta is no size."
        );
        // One which makes more than it says : stopped where it does, not after.
        assert!(apply_delta(b"abc", &[3, 4, 0x90, 3, 0x90, 3]).is_err());
        assert!(apply_delta(b"abc", &[3, 2, 3, b'x', b'y', b'z']).is_err());
    }

    #[test]
    fn the_objects_of_a_pack_have_an_end() {
        let big = Object { kind: Kind::Blob, data: vec![0; 70_000] };
        let pack = write(&[(Oid::of("blob", &big.data), &big)]);
        assert!(read_within(&pack, &|_| None, 70_000).is_ok());
        assert_eq!(
            read_within(&pack, &|_| None, 69_999).expect_err("refused").to_string(),
            "The pack is too large : its objects are more than 4 GiB together."
        );
        // A few bytes of a delta copy their base as often as they like : what they would make counts before it is
        // made (64 KiB a thousand times here), and again once it is.
        let base = entry(3, 0x10000, &[], &vec![0; 0x10000]);
        let mut delta = vec![0x80, 0x80, 0x04, 0x80, 0x80, 0xa0, 0x1f];
        delta.extend(std::iter::repeat_n(0x80, 1000));
        let bomb = entry(6, delta.len(), &[u8::try_from(base.len()).expect("a short entry")], &delta);
        let pack = pack_of(2, &[base, bomb]);
        assert_eq!(read_within(&pack, &|_| None, 80 << 20).expect("room for all of it").len(), 2);
        assert!(
            read_within(&pack, &|_| None, 8 << 20)
                .expect_err("refused")
                .to_string()
                .starts_with("The pack is too large")
        );
    }
}
