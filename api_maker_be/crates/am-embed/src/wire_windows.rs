//! The pipe of a runner to its backend on Windows, read and written by the agent itself (`wire.rs` is the one of Unix).
//!
//! On Windows only a runner of the machine of the backend has an agent : the runners of the sandboxes are Linux
//! containers, whose agents are built for Linux. Such a runner is started with two pipes, its standard input and
//! output, and names them by numbers as a runner of Unix names its descriptors ([`crate::RawFd`]). The agent takes
//! copies of the handles : what the runtime does with its own never closes them.
//!
//! Windows says of an anonymous pipe neither when it has something to read nor when it has room : the agent reads
//! and writes its copies on threads of the agent which may wait ([`tokio::fs::File`]), a read until frames arrive.
#![allow(
    unsafe_code,
    reason = "the pipe of the process is taken over by its handles, which the runner names by their numbers"
)]

use std::os::windows::io::{AsRawHandle as _, BorrowedHandle, OwnedHandle, RawHandle};

use am_sandbox::{Reader, Writer};

use crate::RawFd;

/// `FILE_TYPE_PIPE` of `GetFileType` : an anonymous pipe, a named one, or a socket.
const FILE_TYPE_PIPE: u32 = 3;

#[link(name = "kernel32")]
unsafe extern "system" {
    /// What a handle is : a file, a console, a pipe.
    fn GetFileType(file: RawHandle) -> u32;
}

/// The handle a runner names by a number : `0`, `1` and `2` its standard input, output and errors, any other number
/// the handle of that value. `None` for a negative number, and for a standard handle the process does not have.
fn handle_of(number: RawFd) -> Option<BorrowedHandle<'static>> {
    let raw: RawHandle = match number {
        ..0 => return None,
        0 => std::io::stdin().as_raw_handle(),
        1 => std::io::stdout().as_raw_handle(),
        2 => std::io::stderr().as_raw_handle(),
        // A handle is a number of the process, which a pointer carries.
        value => value as usize as RawHandle,
    };
    // SAFETY: a handle of this process which the runner keeps open for as long as it runs (not null, which is no
    // handle) : it is borrowed while a copy of it is made.
    (!raw.is_null()).then(|| unsafe { BorrowedHandle::borrow_raw(raw) })
}

/// Whether a handle is a pipe : an anonymous pipe, a named one, or a socket, which Windows names alike.
fn is_pipe(handle: &OwnedHandle) -> bool {
    // SAFETY: a handle this process owns, open while it is asked.
    unsafe { GetFileType(handle.as_raw_handle()) == FILE_TYPE_PIPE }
}

/// The pipe of a runner, as the agent reads and writes it : `input` and `output` are the numbers of the handles the
/// runner would read its frames from and write them to (`0` and `1` unless the runner moved them). Called inside the
/// runtime the pipe is read on.
///
/// # Errors
///
/// When they are no pipes, or the system refuses to hand a copy of them over.
pub(crate) fn take_over(input: RawFd, output: RawFd) -> std::io::Result<(Reader, Writer)> {
    let (Some(input), Some(output)) = (handle_of(input), handle_of(output)) else {
        return Err(std::io::Error::other("the pipe of the runner is named by no descriptor"));
    };
    let (input, output) = (input.try_clone_to_owned()?, output.try_clone_to_owned()?);
    // Both are looked at before either is taken : a runner whose pipe can not be taken keeps it as it was.
    if !is_pipe(&input) || !is_pipe(&output) {
        return Err(std::io::Error::other("the pipe of the runner is neither a socket nor a pipe"));
    }
    let reader: Reader = Box::new(tokio::fs::File::from_std(std::fs::File::from(input)));
    let writer: Writer = Box::new(tokio::fs::File::from_std(std::fs::File::from(output)));
    Ok((reader, writer))
}
