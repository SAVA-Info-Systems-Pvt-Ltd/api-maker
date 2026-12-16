//! The functions of the library before a runner handed its pipe over : none of these tests does, each test of
//! `tests/` which does is a process of its own (an agent has the pipe of its process, once).

use std::ffi::CStr;

use super::*;

fn taken(bytes: AmBytes) -> Vec<u8> {
    // SAFETY: the bytes are the library's, read before they are given back.
    let read = unsafe { super::bytes(bytes.ptr, bytes.len) }.to_vec();
    // SAFETY: given back once.
    unsafe { am_agent_free(bytes) };
    read
}

#[test]
fn the_name_of_the_build_ends_with_a_zero_byte() {
    // SAFETY: the library gives a text which ends with a zero byte, kept for as long as the process runs.
    let name = unsafe { CStr::from_ptr(am_agent_build()) }.to_str().expect("text");
    assert_eq!(name, am_embed::build());
    assert_eq!(name.len(), 16);
    assert!(std::ptr::eq(am_agent_build(), am_agent_build()), "the same text every time");
}

#[test]
fn without_a_pipe_nothing_answers() {
    let (api, args) = ("db.getAll", "[{}]");
    // SAFETY: the texts are given with their lengths.
    assert_eq!(unsafe { am_agent_call(1, 1, api.as_ptr(), api.len(), args.as_ptr(), args.len(), 3) }, 0);
    // What is said and printed is for nobody : nothing breaks.
    // SAFETY: the texts are given with their lengths, or are none.
    unsafe {
        am_agent_say(0, api.as_ptr(), api.len());
        am_agent_say(1, std::ptr::null(), 0);
        am_agent_print(api.as_ptr(), api.len());
        am_agent_print(std::ptr::null(), 5);
    }
}

#[test]
fn a_runner_without_a_function_for_its_messages_is_refused() {
    let runtime = "node v24.9.0";
    let mut error = no_bytes();
    // SAFETY: the text is given with its length, the error can be written to ; no descriptor is read.
    let attached = unsafe { am_agent_attach(-1, -1, runtime.as_ptr(), runtime.len(), AM_REFS, None, &raw mut error) };
    assert_eq!(attached, -1);
    assert_eq!(String::from_utf8(taken(error)).expect("text"), "the runner gives no function for its messages");
    assert!(ATTACHED.get().is_none(), "nothing was attached");
}

#[test]
fn bytes_are_read_by_their_length_and_given_back_once() {
    let given = AmBytes::of(b"hello \xff".to_vec());
    assert_eq!((given.len, given.cap >= 7), (7, true));
    // SAFETY: seven bytes the library holds.
    assert_eq!(unsafe { text(given.ptr, given.len) }, "hello \u{fffd}");
    assert_eq!(taken(given), b"hello \xff");
    // Nothing is nothing, whatever its length says ; and nothing is given back without harm.
    // SAFETY: no byte is read.
    assert!(unsafe { bytes(std::ptr::null(), 9) }.is_empty());
    let text = "x";
    // SAFETY: no byte is read of a text of no length.
    assert!(unsafe { bytes(text.as_ptr(), 0) }.is_empty());
    // SAFETY: nothing is freed.
    unsafe { am_agent_free(no_bytes()) };
    // An empty text of the library is given back like any other.
    assert_eq!(taken(AmBytes::of(Vec::new())), b"");
}

#[test]
fn what_a_runner_says_of_itself_is_a_bit() {
    assert_eq!(AM_REFS, 2);
    assert_eq!((Kind::Gone as i32, Kind::Backend as i32, Kind::Agent as i32, Kind::Answer as i32), (0, 1, 2, 3));
}

#[test]
fn the_header_of_c_names_every_function_of_the_library() {
    let header = include_str!("../../am-ffi/include/am_agent.h");
    for function in
        ["am_agent_build", "am_agent_attach", "am_agent_call", "am_agent_say", "am_agent_print", "am_agent_free"]
    {
        assert!(header.contains(&format!("{function}(")), "{function} is missing in am_agent.h");
    }
    for (name, value) in [("AM_GONE", 0), ("AM_BACKEND", 1), ("AM_AGENT", 2), ("AM_ANSWER", 3), ("AM_REFS", 2)] {
        assert!(header.contains(&format!("#define {name} {value}")), "{name} is not {value} in am_agent.h");
    }
    // The header declares no function the library does not have : a declaration starts its line.
    let declared: Vec<&str> = header
        .lines()
        .filter(|line| !line.starts_with([' ', '/', '*', '#']))
        .filter_map(|line| line.split_once("am_agent_").and_then(|(_, rest)| rest.split_once('(')))
        .map(|(name, _)| name)
        .collect();
    assert_eq!(declared, ["build", "attach", "call", "say", "print", "free"]);
}
