//! What a runner says is heard or left, never a panic. A runner runs the code of an account, and that code can
//! write to the pipe of its runner : frames made by chance, and good ones broken by chance, are given to what
//! finds whom a frame is for, to what reads its values, and to a link which listens.

#[path = "../../am-value/tests/common/chance.rs"]
mod chance;

use std::sync::Arc;

use am_sandbox::{Hello, Link, framed, head, kind_and_id, members, read_bytes, value};
use chance::{Chance, never_panics};

/// What the frames of a runner are written with, and what breaks them.
const PIECES: [&str; 44] = [
    "{",
    "}",
    "[",
    "]",
    ",",
    ":",
    "\"",
    "\\",
    "\\\"",
    "\\u0000",
    "\"t\"",
    "\"id\"",
    "\"run\"",
    "\"ok\"",
    "\"value\"",
    "\"errors\"",
    "\"exception\"",
    "\"args\"",
    "\"api\"",
    "\"text\"",
    "\"$am\"",
    "\"v\"",
    "\"k\"",
    "\"done\"",
    "\"call\"",
    "\"told\"",
    "\"out\"",
    "\"agent\"",
    "\"settled\"",
    "\"agent.x\"",
    "\"db.getAll\"",
    "\"d\"",
    "\"w\"",
    "\"x\"",
    "true",
    "null",
    "0",
    "17",
    "1.5",
    "-1e400",
    "99999999999999999999",
    " ",
    "\n",
    "é",
];

const GOOD: [&str; 14] = [
    r#"{"t":"done","id":1,"req":{},"res":{"output":[1,{"$am":"d","v":5}],"logs":[]}}"#,
    r#"{"id":2,"res":{"output":"x"},"t":"done","plain":true,"missingCode":true}"#,
    r#"{"t":"call","id":3,"run":1,"api":"db.getAll","args":[{"$am":"w","v":{"$am":1}},{"$am":"r","v":["^a","i"]},{"$am":"b","v":"AAEC"}]}"#,
    r#"{"t":"call","id":4,"run":99,"api":"agent.read","args":"none"}"#,
    r#"{"t":"told","id":5,"ok":true,"value":{"$am":"n","v":"Infinity"}}"#,
    r#"{"t":"told","id":5,"ok":false,"errors":[{"code":1,"message":"m"}]}"#,
    r#"{"t":"told","id":6,"ok":false,"exception":{"message":{"a":1},"stack":"s"}}"#,
    r#"{"t":"out","text":"printed\n"}"#,
    r#"{"t":"agent","ok":true}"#,
    r#"{"t":"agent","ok":false,"message":"no"}"#,
    r#"{"t":"settled","id":7}"#,
    r#"{"t":"unknown","id":8}"#,
    r#"{"$am":"x","k":"Long","v":"9007199254740993"}"#,
    r#"[{"$am":"o","v":"5f1a2b3c4d5e6f7a8b9c0d1e"},{"$am":"i","v":"12"},{"$am":"x","k":"Decimal128","v":"1.5"},{"$am":"u"},{"$am":"d","v":"x"}]"#,
];

fn any_frame(chance: &mut Chance) -> Vec<u8> {
    match chance.below(7) {
        0 => chance.pick(&GOOD).as_bytes().to_vec(),
        1..=3 => {
            let good = *chance.pick(&GOOD);
            chance.broken(good, &PIECES).into_bytes()
        }
        4 => chance.text(&PIECES, 16).into_bytes(),
        // Bytes which are no text at all : what starts with a zero byte, and anything.
        5 => [&[0][..], &chance.bytes(20)].concat(),
        _ => chance.bytes(24),
    }
}

#[test]
fn whom_a_frame_is_for_is_found_or_not() {
    never_panics("what finds whom a frame is for", 700, 40_000, any_frame, |frame| {
        let at_its_start = head(frame);
        let anywhere = kind_and_id(frame);
        // What stands at the start of a frame is what is found in it.
        if at_its_start.is_some() {
            assert_eq!(at_its_start, anywhere);
        }
        if let Some(found) = members(frame) {
            for (name, text) in found {
                assert!(name.len() <= frame.len() && text.len() <= frame.len());
            }
        }
        // And the values it holds are read as the values they stand for, and written again.
        if let Ok(read) =
            std::str::from_utf8(frame).map_err(drop).and_then(|text| am_value::json::parse(text).map_err(drop))
        {
            let read = value::read(read);
            let mut written = Vec::new();
            value::write(&mut written, &read);
            assert!(
                am_value::json::parse(&String::from_utf8_lossy(&written)).is_ok(),
                "{}",
                String::from_utf8_lossy(&written)
            );
        }
    });
}

#[test]
fn a_link_hears_any_frame() {
    let runtime =
        tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().expect("a runtime");
    let _inside = runtime.enter();
    {
        // What the link says to its runner (the answers of calls) goes nowhere.
        let said: Arc<parking_lot::Mutex<usize>> = Arc::default();
        let counted = Arc::clone(&said);
        let deliver: Arc<dyn Fn(Vec<u8>) + Send + Sync> = Arc::new(move |_message| *counted.lock() += 1);
        let printed: am_sandbox::Printed = Arc::new(|_text: &str| {});
        let link = Link::here(deliver, "test", Hello { runtime: "test".to_owned(), ..Hello::default() }, Some(printed));
        never_panics("a link which listens", 701, 20_000, any_frame, |frame| {
            link.hear(frame.clone());
        });
        assert!(!link.is_gone());
    }
    // The calls which were heard are answered on the runtime : it ends once they are.
    runtime.shutdown_timeout(std::time::Duration::from_secs(10));
}

#[test]
fn any_bytes_of_a_pipe_are_frames_or_its_end() {
    let runtime = tokio::runtime::Builder::new_current_thread().build().expect("a runtime");
    never_panics(
        "the reader of frames",
        703,
        5000,
        |chance| {
            let mut bytes = Vec::new();
            for _ in 0..chance.below(4) {
                match chance.below(4) {
                    0 => bytes.extend_from_slice(&chance.bytes(9)),
                    // A length which is only said.
                    1 => bytes.extend_from_slice(
                        &u32::try_from(chance.next() & 0xffff_ffff).unwrap_or(u32::MAX).to_be_bytes(),
                    ),
                    _ => bytes.extend_from_slice(&framed(&any_frame(chance))),
                }
            }
            bytes
        },
        |bytes| {
            runtime.block_on(async {
                let mut reader: &[u8] = bytes;
                let mut read = 0;
                while let Some(frame) = read_bytes(&mut reader).await {
                    read += frame.len() + 4;
                    assert!(read <= bytes.len());
                }
            });
        },
    );
}
