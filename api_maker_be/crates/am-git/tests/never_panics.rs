//! What a remote sends is read or refused, never a panic : packs, deltas, frames, objects and whole answers made
//! by chance, and good ones broken by chance (their checksums made right again, so that what is read is what was
//! broken).

#![expect(clippy::expect_used, reason = "tests state what they expect")]

#[path = "../../am-value/tests/common/chance.rs"]
mod chance;

use std::io::Write as _;

use am_git::object::{self, Commit, Kind, Person, TreeEntry};
use am_git::pack::{self, Object};
use am_git::{Oid, Remote, Repo, Request, Response, pkt, remote};
use chance::{Chance, never_panics};
use sha1::{Digest as _, Sha1};

/// The bytes with the checksum a pack ends with.
fn sealed(mut body: Vec<u8>) -> Vec<u8> {
    let mut hasher = Sha1::new();
    hasher.update(&body);
    body.extend_from_slice(&hasher.finalize());
    body
}

fn deflated(data: &[u8]) -> Vec<u8> {
    let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all(data).expect("written");
    encoder.finish().expect("deflated")
}

/// A pack as git writes one : whole objects, a delta against the entry before it, a delta against an id.
fn good_pack() -> Vec<u8> {
    let blob = Object { kind: Kind::Blob, data: b"hello world".to_vec() };
    let tree = Object {
        kind: Kind::Tree,
        data: object::write_tree(&[TreeEntry {
            mode: "100644".to_owned(),
            name: "a".to_owned(),
            oid: Oid::of("blob", &blob.data),
        }]),
    };
    let mut body = pack::write(&[(Oid::of("blob", &blob.data), &blob), (Oid::of("tree", &tree.data), &tree)]);
    body.truncate(body.len() - 20);
    // base 11, result 16 : copy 0..5, insert ", git", copy 5..11
    let delta = [&[11, 16, 0x90, 5, 5][..], b", git", &[0x91, 5, 6]].concat();
    let whole = [&[0x30 | 11][..], &deflated(b"hello world")].concat();
    body.extend_from_slice(&whole);
    body.push(0x60 | u8::try_from(delta.len()).expect("a short delta"));
    body.push(u8::try_from(whole.len()).expect("a short entry"));
    body.extend_from_slice(&deflated(&delta));
    body.push(0x70 | u8::try_from(delta.len()).expect("a short delta"));
    body.extend_from_slice(&Oid::of("blob", b"hello world").0);
    body.extend_from_slice(&deflated(&delta));
    // Five entries now : the two written, the blob again, and the two deltas.
    body[11] = 5;
    sealed(body)
}

/// Bytes of a good text changed by chance : some replaced, some cut out, some put in.
fn changed(chance: &mut Chance, good: &[u8]) -> Vec<u8> {
    let mut bytes = good.to_vec();
    for _ in 0..=chance.below(4) {
        let at = chance.below(bytes.len() + 1);
        match chance.below(5) {
            0 if at < bytes.len() => bytes[at] = (chance.next() & 0xff) as u8,
            1 if at < bytes.len() => bytes[at] ^= 1 << chance.below(8),
            2 => drop(bytes.drain(at..(at + chance.below(6)).min(bytes.len()))),
            3 => {
                let more = chance.bytes(6);
                bytes.splice(at..at, more);
            }
            _ => bytes.truncate(at),
        }
    }
    bytes
}

#[test]
fn any_pack_is_read_or_refused() {
    let good = good_pack();
    let objects = pack::read(&good, &|_| None).expect("the good pack");
    assert_eq!(objects.len(), 3, "the blob (twice in the pack), the tree, and what both deltas make of the blob");
    let outside = Object { kind: Kind::Blob, data: b"hello world".to_vec() };
    never_panics(
        "the reader of a pack",
        300,
        6000,
        |chance| {
            let body = &good[..good.len() - 20];
            let pack = match chance.below(8) {
                // Broken, the checksum right again.
                0..=4 => {
                    let mut body = changed(chance, body);
                    // The start as it is more often than not : what comes after it is what is read.
                    if chance.once_in(4) && body.len() > 12 {
                        body[..8].copy_from_slice(b"PACK\x00\x00\x00\x02");
                    }
                    sealed(body)
                }
                // A start, then anything.
                5 | 6 => {
                    let mut body = b"PACK\x00\x00\x00\x02".to_vec();
                    body.extend_from_slice(&u32::try_from(chance.below(5)).unwrap_or(0).to_be_bytes());
                    body.extend_from_slice(&chance.bytes(60));
                    sealed(body)
                }
                _ => chance.bytes(64),
            };
            (pack, chance.once_in(2))
        },
        |(pack, knows)| {
            let known = |_: &Oid| knows.then(|| outside.clone());
            if let Ok(objects) = pack::read(pack, &known) {
                // What is read is what it is named by.
                for (oid, object) in &objects {
                    assert_eq!(*oid, Oid::of(object.kind.name(), &object.data));
                }
            }
        },
    );
}

#[test]
fn any_delta_is_applied_or_refused() {
    let good = [&[11, 16, 0x90, 5, 5][..], b", git", &[0x91, 5, 6]].concat();
    never_panics(
        "a delta",
        301,
        20_000,
        |chance| {
            let base = if chance.once_in(2) { b"hello world".to_vec() } else { chance.bytes(40) };
            let delta = match chance.below(3) {
                0 => changed(chance, &good),
                // The sizes right, then instructions of any kind.
                1 => {
                    let mut delta =
                        vec![u8::try_from(base.len()).unwrap_or(0), u8::try_from(chance.below(100)).unwrap_or(0)];
                    delta.extend_from_slice(&chance.bytes(24));
                    delta
                }
                _ => chance.bytes(24),
            };
            (base, delta)
        },
        |(base, delta)| {
            if let Ok(made) = pack::apply_delta(base, delta) {
                // No delta of 26 bytes makes more than its instructions can : an insert is 127 bytes at most, a copy
                // the 40 of its base.
                assert!(made.len() <= 26 * 127, "{} bytes", made.len());
            }
        },
    );
    assert_eq!(pack::apply_delta(b"hello world", &good).expect("applied"), b"hello, git world");
}

/// What frames and lines of the protocol are written with.
const PIECES: [&str; 30] = [
    "0000",
    "0001",
    "0002",
    "0003",
    "0004",
    "0005",
    "0008",
    "000a",
    "001e",
    "ffff",
    "fffe",
    "+004",
    "-001",
    "00zz",
    "# service=git-upload-pack\n",
    "# service=git-receive-pack\n",
    "ce013625030ba8dba906f756967f9e9ca394464a",
    " ",
    "\0",
    "\n",
    "HEAD",
    "refs/heads/main",
    "shallow ",
    "side-band-64k",
    "symref=HEAD:refs/heads/main",
    "NAK\n",
    "ACK ",
    "ERR ",
    "PACK",
    "unpack ok\n",
];

#[test]
fn any_frames_are_read_or_refused() {
    never_panics(
        "the reader of frames",
        302,
        20_000,
        |chance| if chance.once_in(3) { chance.bytes(40) } else { chance.text(&PIECES, 10).into_bytes() },
        |bytes| {
            let mut reader = pkt::Reader::new(bytes);
            // No more frames than bytes : every frame which is read takes four of them at least.
            for _ in 0..=bytes.len() {
                match reader.next_pkt() {
                    Ok(Some(pkt::Pkt::Data(data))) => drop(pkt::text(data)),
                    Ok(Some(_)) => {}
                    Ok(None) | Err(_) => break,
                }
                assert!(reader.rest().len() <= bytes.len());
            }
        },
    );
}

#[test]
fn any_object_is_read_or_refused() {
    let blob = Oid::of("blob", b"x");
    let tree = object::write_tree(&[
        TreeEntry { mode: "100644".to_owned(), name: "a.ts".to_owned(), oid: blob },
        TreeEntry { mode: "40000".to_owned(), name: "src".to_owned(), oid: Oid::of("tree", b"") },
    ]);
    never_panics(
        "the reader of a tree",
        303,
        10_000,
        |chance| if chance.once_in(4) { chance.bytes(60) } else { changed(chance, &tree) },
        |bytes| {
            if let Ok(entries) = object::parse_tree(bytes) {
                for entry in &entries {
                    let _ = (entry.is_tree(), entry.is_file());
                }
                let _ = object::write_tree(&entries);
            }
        },
    );

    let person = Person {
        name: "Dev".to_owned(),
        email: "dev@example.com".to_owned(),
        timestamp: 1_700_000_000,
        offset_minutes: -330,
    };
    let commit = Commit {
        tree: Oid::of("tree", b""),
        parents: vec![blob],
        author: person.clone(),
        committer: person,
        message: "Changes\n".to_owned(),
    }
    .write();
    let commit = String::from_utf8(commit).expect("a text");
    let pieces = [
        "tree ",
        "parent ",
        "author ",
        "committer ",
        "gpgsig ",
        " <",
        "> ",
        "<",
        ">",
        " ",
        "\n",
        "\n\n",
        "+0530",
        "-",
        "+",
        "1700000000",
        "99999999999999999999",
        "ce013625030ba8dba906f756967f9e9ca394464a",
        "é",
        "",
    ];
    never_panics(
        "the reader of a commit",
        304,
        20_000,
        |chance| if chance.once_in(4) { chance.text(&pieces, 14) } else { chance.broken(&commit, &pieces) },
        |text| {
            if let Ok(commit) = Commit::parse(text.as_bytes()) {
                // What was read is written, and read again.
                let _ = Commit::parse(&commit.write());
                let _ = (commit.author.line(), commit.committer.line());
            }
        },
    );
    never_panics(
        "the reader of an id",
        305,
        5000,
        |chance| {
            (
                chance.text(&["ce013625030ba8dba906f756967f9e9ca394464a", "0", "f", "g", "Z", " ", "é"], 6),
                chance.bytes(24),
            )
        },
        |(text, bytes)| {
            let _ = Oid::parse(text).map(|oid| (oid.to_hex(), oid.is_zero(), oid.to_string()));
            let _ = Oid::from_bytes(bytes);
            let _ = Remote::of(text);
        },
    );
    never_panics(
        "the address of a remote",
        306,
        5000,
        |chance| {
            chance.text(&["https://", "http://", "@", ":", "/", "user", "p%40ss", "host", "é", ".git", "?", "#"], 8)
        },
        |url| {
            let remote = Remote::of(url);
            assert!(remote.url.len() <= url.len());
        },
    );
}

/// A remote which answers what it was given, one answer after the other, the last one again and again.
struct Answers(parking_lot::Mutex<Vec<Response>>);

impl am_git::Http for Answers {
    async fn send(&self, _request: Request) -> Result<Response, String> {
        let mut answers = self.0.lock();
        if answers.len() > 1 {
            Ok(answers.remove(0))
        } else {
            answers.first().cloned().ok_or_else(|| "no answer".to_owned())
        }
    }
}

fn answer(service: &str, kind: &str, body: Vec<u8>) -> Response {
    Response {
        status: 200,
        status_text: "OK".to_owned(),
        headers: vec![("Content-Type".to_owned(), format!("application/x-{service}-{kind}"))],
        body,
    }
}

fn frames(lines: &[&[u8]]) -> Vec<u8> {
    lines.iter().flat_map(|line| if line.is_empty() { pkt::FLUSH.to_vec() } else { pkt::encode(line) }).collect()
}

#[test]
fn any_answer_of_a_remote_is_read_or_refused() {
    let runtime = tokio::runtime::Builder::new_current_thread().build().expect("a runtime");
    let pack = good_pack();
    let tip = *pack::read(&pack, &|_| None).expect("the good pack").keys().next().expect("an object");
    let advertised = |service: &str| {
        frames(&[
            format!("# service={service}\n").as_bytes(),
            b"",
            format!("{tip} HEAD\0shallow side-band-64k ofs-delta report-status symref=HEAD:refs/heads/main\n")
                .as_bytes(),
            format!("{tip} refs/heads/main\n").as_bytes(),
            b"",
        ])
    };
    // The pack on band 1 of the side band, after the lines which come before it.
    let fetched = [
        frames(&[format!("shallow {tip}\n").as_bytes(), b"", b"NAK\n"]),
        frames(&[&[&[1][..], &pack].concat(), &[2, b'x'], b""]),
    ]
    .concat();
    let reported = frames(&[&[&[1][..], &frames(&[b"unpack ok\n", b"ok refs/heads/main\n", b""])].concat(), b""]);

    // The good answers are read.
    let remote_of = |first: Vec<u8>, second: Vec<u8>, service: &str, kind: &str| {
        Answers(parking_lot::Mutex::new(vec![answer(service, "advertisement", first), answer(service, kind, second)]))
    };
    let remote = Remote::of("https://example.com/x.git");
    let cloned = runtime
        .block_on(remote::clone(
            &remote_of(advertised("git-upload-pack"), fetched.clone(), "git-upload-pack", "result"),
            &remote,
            None,
            Some(1),
        ))
        .expect("a clone");
    assert_eq!((cloned.head, cloned.branch.as_deref()), (Some(tip), Some("main")));
    let pushed = runtime
        .block_on(remote::push(
            &remote_of(advertised("git-receive-pack"), reported.clone(), "git-receive-pack", "result"),
            &remote,
            &cloned,
            "main",
            Some(tip),
            true,
        ))
        .expect("a push");
    assert!(pushed.ok && pushed.refs == [("refs/heads/main".to_owned(), true, String::new())]);

    never_panics(
        "what reads the answers of a remote",
        307,
        4000,
        |chance| {
            let upload = chance.once_in(2);
            let service = if upload { "git-upload-pack" } else { "git-receive-pack" };
            let first = if chance.once_in(2) { advertised(service) } else { changed(chance, &advertised(service)) };
            let good = if upload { &fetched } else { &reported };
            let second = match chance.below(4) {
                0 => good.clone(),
                1 => chance.text(&PIECES, 10).into_bytes(),
                _ => changed(chance, good),
            };
            (upload, first, second, chance.once_in(8))
        },
        |(upload, first, second, plain)| {
            let (service, kind) = if *upload { ("git-upload-pack", "result") } else { ("git-receive-pack", "result") };
            let http = Answers(parking_lot::Mutex::new(vec![
                answer(service, if *plain { "page" } else { "advertisement" }, first.clone()),
                answer(service, kind, second.clone()),
            ]));
            if *upload {
                let _ = runtime.block_on(remote::branches(&http, &remote));
                for branch in [None, Some("main"), Some("dev")] {
                    let http = Answers(parking_lot::Mutex::new(vec![
                        answer(service, "advertisement", first.clone()),
                        answer(service, kind, second.clone()),
                    ]));
                    if let Ok(repo) = runtime.block_on(remote::clone(&http, &remote, branch, Some(1))) {
                        let _ = repo.head_files();
                        let _ = repo.log();
                    }
                }
            } else {
                let mut repo = Repo::new();
                let _ = runtime.block_on(remote::push(&http, &remote, &repo, "main", None, false));
                repo.add_objects(pack::read(&pack, &|_| None).expect("the good pack"));
                let http = Answers(parking_lot::Mutex::new(vec![
                    answer(service, "advertisement", first.clone()),
                    answer(service, kind, second.clone()),
                ]));
                let _ = runtime.block_on(remote::push(&http, &remote, &repo, "main", Some(tip), true));
            }
        },
    );
}
