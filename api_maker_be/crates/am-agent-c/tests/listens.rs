//! A runner which is handed its messages by a function : the functions of the library as the addon of Node.js calls
//! them, over real pipes. One test : an agent has the pipe of its process, once.
// Over the descriptors of Unix (a runner of Windows names its handles : see the tests of am-embed).
#![cfg(unix)]
#![allow(unsafe_code, reason = "the functions of the library are called the way a runner calls them")]

use std::io::{Read as _, Write as _};
use std::os::fd::AsRawFd as _;
use std::sync::mpsc::{Sender, channel};
use std::time::Duration;

use am_agent_c::{AM_REFS, am_agent_attach, am_agent_say, no_bytes};

/// Where the function of the runner puts what it is handed.
static HEARD: parking_lot::Mutex<Option<Sender<(i32, u64, String)>>> = parking_lot::Mutex::new(None);

unsafe extern "C" fn listener(kind: i32, id: u64, text: *const u8, len: usize) {
    // SAFETY: the library gives `len` bytes, which are read before this function is back.
    let text = if len == 0 {
        String::new()
    } else {
        String::from_utf8_lossy(unsafe { std::slice::from_raw_parts(text, len) }).into_owned()
    };
    if let Some(heard) = HEARD.lock().as_ref() {
        let _ = heard.send((kind, id, text));
    }
}

#[test]
fn a_runner_is_handed_its_messages_by_its_own_function() {
    let (told, heard) = channel();
    *HEARD.lock() = Some(told);
    let (input, mut to_agent) = std::io::pipe().expect("a pipe");
    let (mut from_agent, output) = std::io::pipe().expect("a pipe");
    let runtime = "node v24.9.0";
    let mut error = no_bytes();
    // SAFETY: the text is given with its length, the error can be written to, the function lives as long as the process.
    let attached = unsafe {
        am_agent_attach(
            input.as_raw_fd(),
            output.as_raw_fd(),
            runtime.as_ptr(),
            runtime.len(),
            AM_REFS,
            Some(listener),
            &raw mut error,
        )
    };
    assert_eq!(attached, 0);

    to_agent.write_all(&[0, 0, 0, 19]).expect("written");
    to_agent.write_all(br#"{"t":"hello","v":1}"#).expect("written");
    assert_eq!(
        heard.recv_timeout(Duration::from_secs(5)).expect("a message"),
        (1, 0, r#"{"t":"hello","v":1}"#.to_owned())
    );

    let said = r#"{"t":"hello","v":1,"runtime":"node v24.9.0"}"#;
    // SAFETY: the text is given with its length.
    unsafe { am_agent_say(0, said.as_ptr(), said.len()) };
    let mut frame = vec![0_u8; 4 + said.len()];
    from_agent.read_exact(&mut frame).expect("a frame");
    assert_eq!(&frame[4..], said.as_bytes());

    // The backend goes : the function is told, with no message.
    drop(to_agent);
    assert_eq!(heard.recv_timeout(Duration::from_secs(5)).expect("the end"), (0, 0, String::new()));
}
